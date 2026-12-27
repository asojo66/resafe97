//! Director 5 movie player: score, events, sound and video.
//! The game's behaviour is in its own Lingo, which is interpreted as is.
pub mod assets;
mod builtins;
pub mod driver;
mod interp;
pub mod platform;
mod qtvr;
mod render;
mod the;
mod transition;
mod tweaks;

use crate::{audio::Pcm, director::{kind, Special}, lingo::{parse::*, value::*}, video::{Clip, Reel}};
use assets::*;
use platform::*;
use std::{cell::RefCell, collections::{HashMap, VecDeque}, path::PathBuf, rc::Rc};

pub const CHANNELS: usize = 48;
pub const STAGE: (usize, usize) = (640, 480);
/// The picture is composed at twice the resolution: panoramas and texts look sharper.
pub const SCALE: usize = 2;
pub const WIN: (usize, usize) = (STAGE.0 * SCALE, STAGE.1 * SCALE);

/// A cast library within a movie.
#[derive(Clone)]
pub struct LibRef {
    pub name: String,
    pub file: Rc<CastFile>,
    pub index: usize,
}

pub struct Movie {
    /// Name without extension, in upper case.
    pub name: String,
    /// Room it belongs to ("" for the main movie).
    pub room: String,
    pub libs: Vec<LibRef>,
}

pub struct Video {
    pub member: MemberId,
    clip: Rc<Clip>,
    reel: Option<Reel>,
    t: f64,
    rate: f64,
    base: f64,
    looped: bool,
    ver: u64,
}

#[derive(Default)]
pub struct Channel {
    pub puppet: bool,
    pub visible: bool,
    pub member: MemberId,
    pub script: MemberId,
    pub ink: u8,
    pub loc: (i32, i32),
    pub size: (i32, i32),
    pub stretch: bool,
    pub color: (u8, u8),
    trails: bool,
    /// Pictures left behind by a sprite with trails, and the last one drawn with its position.
    stamps: Vec<render::Item>,
    last: Option<((i32, i32), render::Item)>,
    cursor: Option<Value>,
    pub video: Option<Video>,
}

struct Sound {
    end: f64,
    looped: bool,
}

#[derive(Default)]
pub struct Input {
    pub mouse: (i32, i32),
    pub down: bool,
    pub right: bool,
    pub keys: Vec<i32>,
    pub key: char,
    pub code: i32,
    pub cmd: bool,
    /// How long `cmd` and `alt` stay valid even if already released.
    pub held: f64,
    pub alt: bool,
    /// A press nobody has handled yet: the panorama picks it up.
    press: Option<(i32, i32, f64)>,
}

#[derive(Default)]
struct FileIo {
    path: Option<PathBuf>,
    data: Vec<u8>,
    pos: usize,
    write: bool,
    status: i32,
}

enum Instance {
    Qtvr(Box<qtvr::Qtvr>),
    File(FileIo),
}

struct Pending {
    movie: String,
    frame: Value,
}

pub struct Player {
    pub plat: Box<dyn Platform>,
    pub files: Files,
    casts: HashMap<PathBuf, Rc<CastFile>>,
    clips: HashMap<PathBuf, Rc<Clip>>,
    pub movie: Movie,
    pub globals: HashMap<Rc<str>, Value>,
    pub ch: Vec<Channel>,
    pub frame: usize,
    /// Counts frame entries: detects the scripts' `go`.
    entered: u64,
    entering: bool,
    deadline: f64,
    wait_click: bool,
    pending: Option<Pending>,
    play_stack: Vec<(String, usize)>,
    pub input: Input,
    events: VecDeque<Event>,
    dont_pass: bool,
    passed: bool,
    pub click_on: usize,
    click_loc: (i32, i32),
    last_click: (f64, i32, i32),
    double_click: bool,
    pub update_lock: bool,
    mouse_script: String,
    key_script: String,
    timer: f64,
    pub sound_level: i32,
    sounds: HashMap<Voice, Sound>,
    sound_volume: HashMap<Voice, f32>,
    pcms: HashMap<PathBuf, Rc<Pcm>>,
    ds: Vec<(Option<Rc<Pcm>>, i32)>,
    instances: Vec<Instance>,
    paused: bool,
    /// `continue`: moves on without repeating exitFrame.
    resume: bool,
    pub cursor: Cursor,
    pub quit: bool,
    /// Cuts running scripts short (quitting, or an endless loop in tests).
    abort: bool,
    depth: usize,
    /// Running handlers, to diagnose hangs.
    pub trace: Vec<String>,
    parsed: HashMap<String, Rc<Vec<Stmt>>>,
    exprs: HashMap<String, Rc<Expr>>,
    rng: u64,
    pub log: Vec<String>,
    pub verbose: bool,
    pub fb: Vec<u32>,
    drawn: Vec<render::Item>,
    changed: bool,
    last_pump: f64,
    last_update: f64,
    transition: Option<transition::Transition>,
    fading: bool,
    /// (channel, start, duration) of `sound fadeOut`.
    fades: Vec<(Voice, f64, f64)>,
    /// Channel of the panorama being dragged.
    grab: Option<usize>,
    last_key: f64,
    /// Videos created so far: tells apart two that take turns in a channel.
    videos: u64,
    /// Field of view chosen by the player: it stays when moving to another place.
    zoom: f32,
    fonts: Vec<fontdue::Font>,
    text_images: HashMap<(usize, usize, u16, (i32, i32)), render::TextImage>,
}

impl Player {
    pub fn new(files: Files, plat: Box<dyn Platform>) -> Result<Player, String> {
        let rng = plat.seed() | 1;
        let mut p = Player {
            plat, files, casts: HashMap::new(), clips: HashMap::new(), movie: Movie { name: String::new(), room: String::new(), libs: vec![] },
            globals: HashMap::new(), ch: vec![], frame: 0, entered: 0, entering: false, deadline: 0.0, wait_click: false, pending: None, play_stack: vec![],
            input: Input::default(), events: VecDeque::new(), dont_pass: false, passed: false, click_on: 0, click_loc: (0, 0), last_click: (-9.0, 0, 0), double_click: false,
            update_lock: false, mouse_script: String::new(), key_script: String::new(), timer: 0.0, sound_level: 7, sounds: HashMap::new(), sound_volume: HashMap::new(),
            pcms: HashMap::new(), ds: vec![], instances: vec![], paused: false, resume: false, cursor: Cursor::Arrow, quit: false, abort: false, depth: 0, trace: vec![],
            parsed: HashMap::new(), exprs: HashMap::new(), rng, log: vec![], verbose: false,
            fb: vec![0; WIN.0 * WIN.1], drawn: vec![], changed: true, last_pump: 0.0, last_update: 0.0, transition: None, fading: false, fades: vec![], grab: None, last_key: 0.0, videos: 0, zoom: qtvr::FOV, fonts: render::fonts(), text_images: HashMap::new(),
        };
        if p.fonts.is_empty() { p.note("no usable font found: texts will be missing".into()) }
        p.load_movie("SC_ENG", &Value::Int(1))?;
        Ok(p)
    }

    pub fn note(&mut self, m: String) {
        if self.verbose { eprintln!("[{} f{}] {m}", self.movie.name, self.frame) }
        let m = format!("{} f{}: {m}", self.movie.name, self.frame);
        if !self.log.contains(&m) { self.log.push(m) }
    }

    // ---- Movies and frames

    fn cast(&mut self, name: &str) -> Result<(Rc<CastFile>, String), String> {
        let (file, scripts, room) = self.files.movie(name).ok_or_else(|| format!("cannot find movie {name}"))?;
        if let Some(c) = self.casts.get(&file) { return Ok((c.clone(), room)) }
        let c = Rc::new(CastFile::open(&file, &scripts)?);
        self.casts.insert(file, c.clone());
        Ok((c, room))
    }

    fn load_movie(&mut self, name: &str, frame: &Value) -> Result<(), String> {
        let (file, room) = self.cast(name)?;
        if !self.movie.libs.is_empty() { self.send_movie("stopmovie") }
        for c in 0..self.ch.len() { self.drop_video(c) }
        for v in 1..=8 { self.stop_sound(v) }
        let mut libs = vec![];
        for (i, l) in file.dir.libs.iter().enumerate() {
            libs.push(if l.path.is_empty() { LibRef { name: l.name.clone(), file: file.clone(), index: i } } else {
                LibRef { name: l.name.clone(), file: self.cast(&l.path)?.0, index: 0 }
            });
        }
        let stem = name.rsplit(['\\', '/', ':']).next().unwrap().split('.').next().unwrap().to_uppercase();
        if self.verbose { eprintln!("== movie {stem} ({room})") }
        let keep: Vec<_> = libs.iter().map(|l: &LibRef| Rc::as_ptr(&l.file)).collect();
        self.movie = Movie { name: stem, room, libs };
        self.ch = (0..=CHANNELS).map(|_| Channel { visible: true, ..Default::default() }).collect();
        self.events.clear();
        self.input.press = None;
        self.clips.clear();
        self.grab = None;
        self.resume = false;
        self.text_images.clear();
        // each movie is read from disk again; shared casts keep their changes
        file.reset();
        self.casts.retain(|p, c| keep.contains(&Rc::as_ptr(c)) || p.file_stem().is_some_and(|s| s.to_string_lossy().to_uppercase().contains("ENG")));
        self.paused = false;
        self.frame = self.frame_number(frame).unwrap_or(1);
        self.load_channels();
        let mark = self.entered;
        self.send_movie("startmovie");
        if self.entered == mark && self.pending.is_none() { self.enter_frame(self.frame) }
        Ok(())
    }

    pub fn frames(&self) -> usize { self.movie.libs[0].file.dir.score.frames.len() }

    fn special(&self) -> Special {
        self.movie.libs[0].file.dir.score.special.get(self.frame.wrapping_sub(1)).copied().unwrap_or_default()
    }

    pub fn label(&self, name: &str) -> Option<usize> {
        self.movie.libs[0].file.dir.labels.iter().find(|l| l.1.eq_ignore_ascii_case(name)).map(|l| l.0 as usize)
    }

    pub fn frame_label(&self) -> Option<&str> {
        self.movie.libs[0].file.dir.labels.iter().find(|l| l.0 as usize == self.frame).map(|l| l.1.as_str())
    }

    fn frame_number(&mut self, v: &Value) -> Option<usize> {
        let labels = &self.movie.libs[0].file.dir.labels;
        let r = match v {
            Value::Str(s) => self.label(s),
            Value::Sym(s) => {
                let mut l: Vec<usize> = labels.iter().map(|l| l.0 as usize).collect();
                l.sort();
                match s.to_ascii_lowercase().as_str() {
                    "next" => l.iter().copied().find(|&f| f > self.frame),
                    "previous" => l.iter().rev().copied().find(|&f| f < self.frame),
                    _ => l.iter().rev().copied().find(|&f| f <= self.frame),
                }
            }
            v => Some(v.int().max(0) as usize),
        };
        let r = r.filter(|&f| f >= 1 && f <= self.frames());
        if r.is_none() { self.note(format!("go to a missing frame: {}", v.repr())) }
        r
    }

    /// `go`: loads the frame at once; the rest of the handler already sees the new sprites.
    fn go(&mut self, frame: &Value, movie: Option<&Value>) {
        if self.pending.is_some() { return }
        if let Some(m) = movie {
            self.pending = Some(Pending { movie: m.text(), frame: frame.clone() });
            return;
        }
        if let Some(f) = self.frame_number(frame) {
            // `go the frame` from an enterFrame must not re-enter forever
            if !(self.entering && f == self.frame) { self.enter_frame(f) }
        }
    }

    fn enter_frame(&mut self, f: usize) {
        let moved = f != self.frame;
        self.frame = f;
        self.entered += 1;
        self.paused = false;
        self.load_channels();
        let s = self.special();
        let fps = self.movie.libs[0].file.dir.fps as f64;
        self.wait_click = s.tempo == 128;
        let mut len = match s.tempo { 1..=120 => 1.0 / s.tempo as f64, 162.. => 256.0 - s.tempo as f64, _ => 1.0 / fps };
        // the loops of the main movie have no animation: smoother when looking around
        if self.movie.name.starts_with("MAIN") && !moved { len = 1.0 / 60.0 }
        self.deadline = self.plat.now() + len;
        if moved {
            for (i, id) in s.sound.iter().enumerate() {
                if id.1 != 0 { self.puppet_sound(i + 1, *id) }
            }
            if s.transition.1 != 0 { self.transition = self.transition_of(s.transition) }
        }
        if !self.update_lock { self.render() }
        let outer = std::mem::replace(&mut self.entering, true);
        self.send_frame("enterframe");
        self.entering = outer;
    }

    fn load_channels(&mut self) {
        let file = self.movie.libs[0].file.clone();
        let Some(fr) = file.dir.score.frames.get(self.frame - 1) else { return };
        for (i, s) in fr.iter().enumerate().take(CHANNELS) {
            if self.ch[i + 1].puppet { continue }
            let member = self.kept((s.lib.max(1), s.member));
            let c = &mut self.ch[i + 1];
            c.member = member;
            c.script = if s.script.1 == 0 { (0, 0) } else { (s.script.0.max(1), s.script.1) };
            c.ink = s.ink;
            c.loc = (s.x as i32, s.y as i32);
            // without the stretch flag, Director uses the member's size even if the score says otherwise
            c.size = file_size(&self.movie.libs, c.member).filter(|_| !s.stretch).unwrap_or((s.w as i32, s.h as i32));
            c.stretch = s.stretch;
            c.trails = s.trails;
            c.color = s.color;
            self.sync_video(i + 1);
        }
    }

    // ---- Members

    pub fn lib(&self, l: u16) -> Option<&LibRef> { self.movie.libs.get((l as usize).wrapping_sub(1)) }

    pub fn member(&self, id: MemberId) -> Option<&crate::director::Member> {
        let l = self.lib(id.0)?;
        l.file.member(l.index, id.1)
    }

    fn lib_by(&mut self, v: &Value) -> Option<u16> {
        let r = match v {
            Value::Str(n) => self.movie.libs.iter().position(|l| l.name.eq_ignore_ascii_case(n)).map(|i| i as u16 + 1),
            v => Some(v.int() as u16).filter(|&n| self.lib(n).is_some()),
        };
        if r.is_none() { self.note(format!("missing castLib: {}", v.repr())) }
        r
    }

    /// Resolves `member X [of castLib L]`. Number 0 if it does not exist.
    fn find_member(&self, v: &Value, lib: Option<u16>) -> MemberId {
        match v {
            Value::Member(id) => *id,
            Value::Str(n) => {
                for (i, l) in self.movie.libs.iter().enumerate() {
                    if lib.is_some_and(|k| k as usize != i + 1) { continue }
                    if let Some(num) = l.file.named(l.index, n) { return (i as u16 + 1, num) }
                }
                (lib.unwrap_or(1), 0)
            }
            v => {
                let n = v.int();
                if n > 0xFFFF { ((n >> 16) as u16, n as u16) } else { (lib.unwrap_or(1), n.max(0) as u16) }
            }
        }
    }

    fn script_of(&self, id: MemberId) -> Option<Rc<Script>> {
        let l = self.lib(id.0)?;
        l.file.libs[l.index].scripts.get(&id.1).cloned()
    }

    /// The member, or nothing if it is empty or a control this version does without.
    fn kept(&self, id: MemberId) -> MemberId {
        let gone = |m: &crate::director::Member| tweaks::removed(&self.movie.libs[id.0 as usize - 1].file.name, &m.name);
        if id.1 == 0 || self.member(id).is_some_and(gone) { (0, 0) } else { id }
    }

    fn set_member(&mut self, c: usize, id: MemberId) {
        let id = if self.member(id).is_some() { self.kept(id) } else { id };
        // the number is stored even if there is no such member: some scripts overshoot and then correct it
        let size = self.member(id).map(|m| m.size);
        let s = &mut self.ch[c];
        if s.member == id { return }
        s.member = id;
        if let (false, Some(z)) = (s.stretch, size) { s.size = z }
        self.sync_video(c);
    }

    /// Rectangle of a channel in stage coordinates (left, top, right, bottom).
    pub fn rect(&self, c: usize) -> [i32; 4] {
        let s = &self.ch[c];
        let (mut x, mut y) = s.loc;
        if let Some(m) = self.member(s.member) {
            let reg = match (&m.bitmap, m.kind) {
                (Some(b), _) => (b.reg.0, b.reg.1),
                (_, kind::VIDEO) => (m.size.0 / 2, m.size.1 / 2),
                _ => (0, 0),
            };
            let k = |r: i32, a: i32, n: i32| if n > 0 { r * a / n } else { r };
            x -= k(reg.0, s.size.0, m.size.0);
            y -= k(reg.1, s.size.1, m.size.1);
        }
        [x, y, x + s.size.0, y + s.size.1]
    }

    // ---- Video

    fn video_path(&self, id: MemberId) -> Option<PathBuf> {
        let l = self.lib(id.0)?;
        let m = self.member(id)?;
        if let Some(p) = l.file.linked.borrow().get(&(l.index, id.1)) { return self.files.find(p, &self.movie.room) }
        self.files.find(&format!("{}\\{}", m.file.0, m.file.1), &self.movie.room)
    }

    fn clip(&mut self, id: MemberId) -> Option<Rc<Clip>> {
        let Some(path) = self.video_path(id) else {
            let f = self.member(id).map(|m| m.file.clone());
            self.note(format!("video not found: {id:?} {f:?}"));
            return None;
        };
        self.open_clip(path)
    }

    fn open_clip(&mut self, path: PathBuf) -> Option<Rc<Clip>> {
        if let Some(c) = self.clips.get(&path) { return Some(c.clone()) }
        match Clip::open(&path) {
            Ok(c) => { let c = Rc::new(c); self.clips.insert(path, c.clone()); Some(c) }
            Err(e) => { self.note(e); None }
        }
    }

    fn drop_video(&mut self, c: usize) {
        if self.ch[c].video.take().is_some() { self.stop_sound(1000 + c) }
    }

    /// Creates or drops a channel's video depending on the member it shows.
    fn sync_video(&mut self, c: usize) {
        let id = self.ch[c].member;
        if self.ch[c].video.as_ref().is_some_and(|v| v.member == id) { return }
        self.drop_video(c);
        let Some(m) = self.member(id).filter(|m| m.kind == kind::VIDEO) else { return };
        let flags = m.spec.get(8..12).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let Some(clip) = self.clip(id) else { return };
        let mut reel = clip.reel().unwrap_or_else(|e| { self.note(e); None });
        // the first picture must be ready before the frame is drawn, or it flashes black
        if let Some(Err(e)) = reel.as_mut().map(|r| clip.seek(r, clip.sample_at(0.0))) { self.note(e); reel = None }
        let now = self.plat.now();
        self.videos += 1;
        self.ch[c].video = Some(Video { member: id, clip, reel, t: 0.0, rate: 0.0, base: now, looped: flags & 0x10 != 0, ver: self.videos << 32 });
        if flags & 0x100 == 0 { self.set_rate(c, 1.0) }
    }

    fn video_time(&self, c: usize) -> f64 {
        self.ch[c].video.as_ref().map_or(0.0, |v| (v.t + v.rate * (self.plat.now() - v.base)).clamp(0.0, v.clip.duration))
    }

    /// Updates clocks and frames. Returns whether any picture has changed.
    fn tick_videos(&mut self) -> bool {
        let mut changed = false;
        for c in 1..self.ch.len() {
            if self.ch[c].video.is_none() { continue }
            let (t, now) = (self.video_time(c), self.plat.now());
            let v = self.ch[c].video.as_mut().unwrap();
            let ended = v.rate > 0.0 && t >= v.clip.duration || v.rate < 0.0 && t <= 0.0;
            v.t = t;
            v.base = now;
            if ended {
                if v.looped { v.t = 0.0; let r = v.rate; self.set_rate(c, 0.0); self.set_rate(c, r) } else { self.set_rate(c, 0.0) }
            }
            let v = self.ch[c].video.as_mut().unwrap();
            if let Some(r) = &mut v.reel {
                match v.clip.seek(r, v.clip.sample_at(v.t)) {
                    Ok(true) => { v.ver += 1; changed = true }
                    Ok(false) => {}
                    Err(e) => { v.reel = None; self.note(e) }
                }
            }
        }
        changed
    }

    fn set_rate(&mut self, c: usize, rate: f64) {
        let (t, now) = (self.video_time(c), self.plat.now());
        let Some(v) = self.ch[c].video.as_mut() else { return };
        v.t = t;
        // playing from the end means rewinding
        if rate > 0.0 && v.rate == 0.0 && t >= v.clip.duration - 1e-6 { v.t = 0.0 }
        v.rate = rate;
        v.base = now;
        let (t, pcm) = (v.t, v.clip.sound.clone());
        self.stop_sound(1000 + c);
        if let (true, Some(p)) = (rate > 0.0, pcm) { self.start_sound(1000 + c, p, false, t) }
    }

    fn set_time(&mut self, c: usize, t: f64) {
        let now = self.plat.now();
        let Some(v) = self.ch[c].video.as_mut() else { return };
        v.t = t.clamp(0.0, v.clip.duration);
        v.base = now;
        let r = v.rate;
        if r != 0.0 { self.set_rate(c, r) }
    }

    // ---- Sound

    fn gain(&self, v: Voice) -> f32 {
        let own = if v >= 100 && v < 1000 { 10f32.powf(self.ds.get(v - 100).map_or(0, |d| d.1) as f32 / 2000.0) } else { self.sound_volume.get(&v).copied().unwrap_or(1.0) };
        own * self.sound_level as f32 / 7.0
    }

    fn start_sound(&mut self, v: Voice, pcm: Rc<Pcm>, looped: bool, from: f64) {
        // a fade of the previous sound must not cut this one
        self.fades.retain(|f| f.0 != v);
        let end = if looped { f64::INFINITY } else { self.plat.now() + (pcm.seconds() - from).max(0.0) };
        let g = self.gain(v);
        self.plat.play(v, &pcm, looped, from, g);
        self.sounds.insert(v, Sound { end, looped });
    }

    fn stop_sound(&mut self, v: Voice) {
        self.fades.retain(|f| f.0 != v);
        if self.sounds.remove(&v).is_some() { self.plat.stop(v) }
    }

    fn busy(&self, v: Voice) -> bool {
        self.sounds.get(&v).is_some_and(|s| s.looped || s.end > self.plat.now())
    }

    fn refresh_volume(&mut self) {
        for v in self.sounds.keys().copied().collect::<Vec<_>>() { let g = self.gain(v); self.plat.volume(v, g) }
    }

    fn puppet_sound(&mut self, chan: usize, id: MemberId) {
        let Some(l) = self.lib(id.0).cloned() else { return };
        let Some(id) = self.sound_member(id) else { return self.note(format!("sound without data: {id:?}")) };
        // bit 16 of the member's options: no loop
        let looped = self.member(id).is_some_and(|m| m.flags & 16 == 0 && m.file.1.is_empty());
        // some members only point to a file on the CD
        let linked = self.member(id).map(|m| format!("{}\\{}", m.file.0, m.file.1)).filter(|f| f.len() > 1);
        match l.file.sound(l.index, id.1).or_else(|| self.pcm_file(&linked?)) {
            Some(p) => self.start_sound(chan, p, looped, 0.0),
            None => self.note(format!("sound without data: {id:?}")),
        }
    }

    /// Some pictures share their name with a sound: find the one that plays.
    fn sound_member(&self, id: MemberId) -> Option<MemberId> {
        let m = self.member(id)?;
        if m.kind == kind::SOUND { return Some(id) }
        let l = self.lib(id.0)?;
        l.file.dir.libs[l.index].members.iter().find(|x| x.kind == kind::SOUND && x.name.eq_ignore_ascii_case(&m.name)).map(|x| (id.0, x.num))
    }

    fn pcm_file(&mut self, path: &str) -> Option<Rc<Pcm>> {
        let f = self.files.find(path, &self.movie.room)?;
        if let Some(p) = self.pcms.get(&f) { return Some(p.clone()) }
        match crate::audio::load(&f) {
            Ok(p) => { let p = Rc::new(p); self.pcms.insert(f, p.clone()); Some(p) }
            Err(e) => { self.note(e); None }
        }
    }

    // ---- Main loop

    /// Services the window, mouse, video and sound.
    fn pump(&mut self) {
        if !self.fading && self.tick_videos() { self.render() }
        for (v, start, len) in self.fades.clone() {
            let k = 1.0 - (self.plat.now() - start) / len;
            if k <= 0.0 { self.stop_sound(v) } else { let g = self.gain(v); self.plat.volume(v, g * k as f32) }
        }
        self.last_pump = self.plat.now();
        let cur = self.sprite_cursor().unwrap_or(self.cursor.clone());
        let changed = std::mem::take(&mut self.changed);
        for e in self.plat.pump(&self.fb, changed, &cur) {
            match &e {
                Event::Move(x, y) => { self.input.mouse = (*x, *y); continue }
                Event::Down => { self.input.down = true; self.input.press = Some((self.input.mouse.0, self.input.mouse.1, self.plat.now())) }
                Event::Up => self.input.down = false,
                Event::RightDown => self.input.right = true,
                Event::RightUp => self.input.right = false,
                Event::Key { ch, code, cmd, alt } => {
                    if !self.input.keys.contains(code) { self.input.keys.push(*code) }
                    (self.input.cmd, self.input.alt) = (*cmd, *alt);
                    // `the key` is the last character: modifiers do not count
                    if !matches!(code, 16..=18) { (self.input.key, self.input.code) = (*ch, *code) }
                }
                Event::KeyUp(c) => { self.input.keys.retain(|k| k != c); continue }
                Event::Quit => { self.stop_all(); continue }
            }
            self.events.push_back(e);
        }
    }

    pub fn stop_all(&mut self) {
        if self.depth > 0 { let m = format!("quit during {}", self.trace.join(" > ")); self.note(m) }
        self.quit = true;
        self.abort = true;
    }

    /// State query from a busy-wait loop: keeps the window alive.
    fn soft_pump(&mut self) {
        self.plat.spin();
        if self.plat.now() - self.last_pump >= 1.0 / 60.0 { self.pump() }
    }

    fn sprite_cursor(&self) -> Option<Cursor> {
        let (x, y) = self.input.mouse;
        (1..self.ch.len()).rev().find(|&c| self.ch[c].cursor.is_some() && self.hit(c, x, y)).and_then(|c| self.cursor_value(self.ch[c].cursor.as_ref()?))
    }

    fn cursor_value(&self, v: &Value) -> Option<Cursor> {
        if let Value::List(l) = v {
            let l = l.v.borrow();
            let (a, m) = (self.find_member(l.first()?, None), self.find_member(l.get(1).unwrap_or(&Value::Void), None));
            let img = |id: MemberId| { let l = self.lib(id.0)?; l.file.image(l.index, id.1, Cut::Opaque) };
            let (a, m) = (img(a)?, img(m));
            // black where the cursor is black, white in the rest of the mask
            let px = (0..a.w * a.h).map(|i| {
                let black = a.px[i] & 0xFFFFFF == 0;
                let inside = m.as_ref().is_none_or(|m| i % a.w < m.w && i / a.w < m.h && m.px[i / a.w * m.w + i % a.w] & 0xFFFFFF == 0);
                if black { 0xFF00_0000 } else if inside { 0xFFFF_FFFF } else { 0 }
            }).collect();
            return Some(Cursor::Custom(Rc::new(Image { w: a.w, h: a.h, px })));
        }
        Some(match v.int() { 200 => Cursor::Hidden, 260 | 280 => Cursor::Hand, 290 | 291 => Cursor::Grab, _ => Cursor::Arrow })
    }

    /// One turn of the playback head: waits for the next frame, handles events and moves on.
    pub fn step(&mut self) {
        self.abort = self.quit;
        if self.quit { return }
        if let Some(p) = self.pending.take() {
            if let Err(e) = self.load_movie(&p.movie, &p.frame) {
                self.note(e);
                if let Some((m, f)) = self.play_stack.pop() { self.pending = Some(Pending { movie: m, frame: Value::Int(f as i32) }) }
            }
            return;
        }
        loop {
            self.pump();
            while let Some(e) = self.events.pop_front() {
                let t = self.plat.now();
                self.dispatch(e);
                self.drop_stale(t);
                if self.pending.is_some() || self.quit { return }
            }
            self.send_movie("idle");
            if self.pending.is_some() || self.quit { return }
            let left = self.deadline - self.plat.now();
            if left <= 0.0 && !self.wait_click && !self.paused { break }
            self.plat.wait(left.clamp(0.0, (1.0f64 / 60.0 - (self.plat.now() - self.last_pump)).max(0.001)));
        }
        let (mark, t) = (self.entered, self.plat.now());
        if !std::mem::take(&mut self.resume) { self.send_frame("exitframe") ; }
        self.drop_stale(t);
        if self.pending.is_some() || self.quit { return }
        if self.entered == mark && !self.paused {
            let next = if self.frame < self.frames() { self.frame + 1 } else { 1 };
            self.enter_frame(next);
        }
    }

    /// Forgets complete clicks made while a long script was blocking the game.
    fn drop_stale(&mut self, since: f64) {
        if self.plat.now() - since < 0.5 { return }
        while let (Some(d), Some(u)) = (self.events.iter().position(|e| *e == Event::Down), self.events.iter().rposition(|e| *e == Event::Up)) {
            if u < d { break }
            self.events.remove(u);
            self.events.remove(d);
        }
    }

    // ---- Events

    /// Is the point inside the sprite? With matte ink only the silhouette counts.
    pub fn hit(&self, c: usize, x: i32, y: i32) -> bool {
        let s = &self.ch[c];
        if !s.visible || s.member.1 == 0 { return false }
        let r = self.rect(c);
        if x < r[0] || y < r[1] || x >= r[2] || y >= r[3] { return false }
        if s.ink == 8 {
            if let Some(i) = self.lib(s.member.0).and_then(|l| l.file.image(l.index, s.member.1, Cut::Matte)) {
                let (sx, sy) = ((x - r[0]) as usize * i.w / (r[2] - r[0]) as usize, (y - r[1]) as usize * i.h / (r[3] - r[1]) as usize);
                return i.px[sy.min(i.h - 1) * i.w + sx.min(i.w - 1)] >> 24 != 0;
            }
        }
        true
    }

    /// A sprite receives clicks if it or its member has a script, even an empty one:
    /// the minesweeper's board is found through `the clickOn` and has nothing else.
    pub fn active(&self, c: usize) -> bool {
        let s = &self.ch[c];
        [s.script, s.member].iter().any(|id| self.script_of(*id).is_some())
    }

    pub fn sprite_at(&self, x: i32, y: i32) -> usize {
        (1..self.ch.len()).rev().find(|&c| self.hit(c, x, y) && self.active(c)).unwrap_or(0)
    }

    fn dispatch(&mut self, e: Event) {
        let (x, y) = self.input.mouse;
        self.dont_pass = false;
        match e {
            Event::Down => {
                self.wait_click = false;
                self.click_on = self.sprite_at(x, y);
                self.click_loc = (x, y);
                let now = self.plat.now();
                let (t, lx, ly) = self.last_click;
                self.double_click = now - t < 0.35 && (x - lx).abs() < 5 && (y - ly).abs() < 5;
                self.last_click = (now, x, y);
                if !self.mouse_script.is_empty() {
                    self.input.press = None;
                    let s = self.mouse_script.clone();
                    self.run_text(&s);
                    if self.dont_pass || self.pending.is_some() { return }
                }
                if self.send_mouse("mousedown", self.click_on) { self.input.press = None }
            }
            Event::Up => {
                let c = if self.click_on != 0 && self.hit(self.click_on, x, y) { self.click_on } else { 0 };
                self.send_mouse("mouseup", c);
            }
            Event::RightDown => { self.click_on = self.sprite_at(x, y); self.send_mouse("rightmousedown", self.click_on); }
            Event::RightUp => { self.send_mouse("rightmouseup", self.click_on); }
            // modifier keys do not generate keyDown
            Event::Key { code: 16..=18, .. } => {}
            Event::Key { ch, cmd, alt, .. } => {
                // a quick press may already have been released when the script asks about it
                (self.input.key, self.input.cmd, self.input.alt, self.input.held) = (ch, cmd, alt, self.plat.now() + 0.15);
                if !self.key_script.is_empty() {
                    let s = self.key_script.clone();
                    self.run_text(&s);
                    if self.dont_pass || self.pending.is_some() { return }
                }
                if !self.send_frame("keydown") { self.send_movie("keydown") }
            }
            _ => {}
        }
    }

    fn send_mouse(&mut self, name: &str, c: usize) -> bool {
        if c != 0 {
            let s = &self.ch[c];
            for id in [s.script, s.member] {
                if self.send_to(id, name) && !std::mem::take(&mut self.passed) { return true }
            }
        }
        let f = self.special().script;
        if self.send_to(f, name) && !std::mem::take(&mut self.passed) { return true }
        self.send_movie_found(name)
    }

    fn send_to(&mut self, id: MemberId, name: &str) -> bool {
        let Some(s) = self.script_of(id) else { return false };
        let Some(h) = s.handler(name).cloned() else { return false };
        self.passed = false;
        self.call(&s, &h, vec![], None);
        true
    }

    fn send_frame(&mut self, name: &str) -> bool { self.send_to(self.special().script, name) }

    fn send_movie(&mut self, name: &str) { self.send_movie_found(name); }

    fn send_movie_found(&mut self, name: &str) -> bool {
        let Some((s, h)) = self.movie_handler(name) else { return false };
        self.call(&s, &h, vec![], None);
        true
    }

    fn movie_handler(&self, name: &str) -> Option<(Rc<Script>, Rc<Handler>)> {
        for l in &self.movie.libs {
            let mut nums: Vec<_> = l.file.libs[l.index].scripts.iter().filter(|(_, s)| s.movie && s.handler(name).is_some()).collect();
            nums.sort_by_key(|(n, _)| **n);
            if let Some((_, s)) = nums.first() { return Some(((*s).clone(), s.handler(name)?.clone())) }
        }
        None
    }
}

fn file_size(libs: &[LibRef], id: MemberId) -> Option<(i32, i32)> {
    let l = libs.get((id.0 as usize).wrapping_sub(1))?;
    l.file.member(l.index, id.1).filter(|m| m.kind == kind::BITMAP || m.kind == kind::VIDEO).map(|m| m.size)
}

pub type Shared = Rc<RefCell<Virtual>>;
