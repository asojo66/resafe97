//! What the player needs from the outside: clock, window, sound and dialogs.
use crate::audio::Pcm;
use super::assets::Image;
use std::{collections::VecDeque, path::PathBuf, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Move(i32, i32),
    Down,
    Up,
    RightDown,
    RightUp,
    /// Character, code (27 = Esc) and modifier keys.
    Key { ch: char, code: i32, cmd: bool, alt: bool },
    KeyUp(i32),
    Quit,
}

#[derive(Clone, Default)]
pub enum Cursor {
    #[default]
    Arrow,
    Hidden,
    Hand,
    Grab,
    Custom(Rc<Image>),
}

/// Sound source: 1-8 Director channels, 100+ DirectSound, 1000+ video of sprite n.
pub type Voice = usize;

pub trait Platform {
    fn now(&self) -> f64;
    /// Presents the picture and collects pending events.
    fn pump(&mut self, fb: &[u32], changed: bool, cursor: &Cursor) -> Vec<Event>;
    /// Lets time go by.
    fn wait(&mut self, secs: f64);
    /// Query inside a busy-wait loop.
    fn spin(&mut self) {}
    fn play(&mut self, _v: Voice, _pcm: &Rc<Pcm>, _looped: bool, _from: f64, _vol: f32) {}
    fn stop(&mut self, _v: Voice) {}
    fn volume(&mut self, _v: Voice, _vol: f32) {}
    fn save_path(&mut self, name: &str) -> Option<PathBuf>;
    fn open_path(&mut self) -> Option<PathBuf>;
    fn alert(&mut self, _msg: &str) {}
    fn seed(&self) -> u64 { 1 }
}

/// Platform without window or sound and with its own clock, for tests.
pub struct Virtual {
    pub time: f64,
    pub script: VecDeque<Event>,
    pub save: PathBuf,
    /// Clicks the mouse if a script has been waiting for too long.
    pub last_event: f64,
    pub auto: bool,
    pub stuck: bool,
    /// Events and screenshots at a fixed time: they arrive even if a script is blocking.
    pub later: Vec<(f64, Later)>,
    down: bool,
}

#[derive(Clone)]
pub enum Later { Event(Event), Shot(PathBuf) }

/// Saves the frame buffer as a PNG.
pub fn save_png(path: &std::path::Path, fb: &[u32]) -> std::io::Result<()> {
    let mut e = png::Encoder::new(std::fs::File::create(path)?, super::WIN.0 as u32, super::WIN.1 as u32);
    e.set_color(png::ColorType::Rgb);
    let d: Vec<u8> = fb.iter().flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect();
    e.write_header()?.write_image_data(&d)?;
    Ok(())
}

impl Virtual {
    pub fn new(save: PathBuf) -> Virtual {
        Virtual { time: 0.0, script: VecDeque::new(), save, last_event: 0.0, auto: false, stuck: false, later: Vec::new(), down: false }
    }
}

impl Platform for std::rc::Rc<std::cell::RefCell<Virtual>> {
    fn now(&self) -> f64 { self.borrow().time }
    fn pump(&mut self, fb: &[u32], _: bool, _: &Cursor) -> Vec<Event> {
        let mut s = self.borrow_mut();
        s.time += 0.004;
        if let Some(i) = s.later.iter().position(|l| l.0 <= s.time) {
            match s.later.remove(i).1 {
                Later::Event(e) => { s.last_event = s.time; return vec![e] }
                Later::Shot(f) => if let Err(e) = save_png(&f, fb) { eprintln!("{}: {e}", f.display()) },
            }
        }
        let e: Vec<Event> = s.script.pop_front().into_iter().collect();
        if !e.is_empty() { s.last_event = s.time }
        if s.auto && e.is_empty() && s.time - s.last_event > 30.0 {
            if s.time - s.last_event > 200.0 { s.stuck = true; return vec![Event::Quit] }
            s.down = !s.down;
            return vec![if s.down { Event::Down } else { Event::Up }];
        }
        if s.down { s.down = false; return e.into_iter().chain([Event::Up]).collect() }
        e
    }
    fn wait(&mut self, secs: f64) { self.borrow_mut().time += secs.max(0.0) }
    fn spin(&mut self) { self.borrow_mut().time += 0.001 }
    fn save_path(&mut self, _: &str) -> Option<PathBuf> { Some(self.borrow().save.clone()) }
    fn open_path(&mut self) -> Option<PathBuf> { let p = self.borrow().save.clone(); p.is_file().then_some(p) }
}
