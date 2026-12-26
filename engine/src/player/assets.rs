//! Finds files from the CD and gives access to decoded cast members.
use crate::{audio::{self, Pcm}, director::{self, kind, Dir, Member, Text}, lingo::parse::{self, Script}};
use std::{cell::RefCell, collections::HashMap, path::{Path, PathBuf}, rc::Rc};

/// 0xAARRGGBB picture.
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

/// How a picture is cut out, depending on the ink.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cut { Opaque, Matte, White }

pub struct Lib {
    index: HashMap<u16, usize>,
    names: HashMap<String, u16>,
    pub scripts: HashMap<u16, Rc<Script>>,
}

/// A loaded Director file, shared between movies (keeps modified texts).
pub struct CastFile {
    pub name: String,
    pub dir: Dir,
    pub libs: Vec<Lib>,
    images: RefCell<HashMap<(usize, u16, Cut), Option<Rc<Image>>>>,
    sounds: RefCell<HashMap<(usize, u16), Option<Rc<Pcm>>>>,
    pub texts: RefCell<HashMap<(usize, u16), Text>>,
    pub scroll: RefCell<HashMap<(usize, u16), i32>>,
    pub linked: RefCell<HashMap<(usize, u16), String>>,
}

fn latin1(p: &Path) -> Result<String, String> {
    Ok(std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?.iter().map(|&b| b as char).collect())
}

impl CastFile {
    pub fn open(path: &Path, scripts: &Path) -> Result<CastFile, String> {
        let dir = Dir::open(path)?;
        let mut libs: Vec<Lib> = dir.libs.iter().map(|l| {
            let mut names = HashMap::new();
            for m in l.members.iter().filter(|m| !m.name.is_empty()) { names.entry(m.name.to_lowercase()).or_insert(m.num); }
            Lib { index: l.members.iter().enumerate().map(|(i, m)| (m.num, i)).collect(), names, scripts: HashMap::new() }
        }).collect();
        let mut files: Vec<PathBuf> = std::fs::read_dir(scripts).map_err(|e| format!("{}: {e}", scripts.display()))?.flatten().map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "ls")).collect();
        files.sort();
        for f in files {
            // "Cast <library> <Type>Script <number>[ - name].ls"
            let stem = f.file_stem().unwrap().to_string_lossy().to_string();
            let Some(rest) = stem.strip_prefix("Cast ") else { continue };
            let Some((k, movie)) = [("CastScript ", false), ("ScoreScript ", false), ("MovieScript ", true), ("ParentScript ", false)].iter().find_map(|(k, m)| rest.find(k).map(|i| ((i, k.len()), *m))) else { continue };
            let lib_name = rest[..k.0].trim();
            let mut tail = rest[k.0 + k.1..].splitn(2, " - ");
            let Some(num) = tail.next().and_then(|n| n.trim().parse::<u16>().ok()) else { continue };
            let name = tail.next().unwrap_or("").to_string();
            // in .cxt files ProjectorRays calls the only library "External"
            let li = dir.libs.iter().position(|l| l.name.eq_ignore_ascii_case(lib_name)).unwrap_or(0);
            // the file name loses some characters: the member's name wins
            let name = libs[li].index.get(&num).map(|&i| dir.libs[li].members[i].name.clone()).filter(|n| !n.is_empty()).unwrap_or(name);
            let mut s = parse::script(&latin1(&f)?, (0, num), &name).map_err(|e| format!("{}: {e}", f.display()))?;
            s.movie = movie;
            libs[li].scripts.insert(num, Rc::new(s));
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        Ok(CastFile { name, dir, libs, images: Default::default(), sounds: Default::default(), texts: Default::default(), scroll: Default::default(), linked: Default::default() })
    }

    /// Forgets the changes made at run time.
    pub fn reset(&self) {
        self.texts.borrow_mut().clear();
        self.scroll.borrow_mut().clear();
        self.linked.borrow_mut().clear();
    }

    pub fn member(&self, lib: usize, num: u16) -> Option<&Member> {
        Some(&self.dir.libs[lib].members[*self.libs[lib].index.get(&num)?])
    }
    pub fn named(&self, lib: usize, name: &str) -> Option<u16> {
        self.libs[lib].names.get(&name.to_lowercase()).copied()
    }

    pub fn text(&self, lib: usize, num: u16) -> Text {
        self.texts.borrow_mut().entry((lib, num)).or_insert_with(|| self.member(lib, num).and_then(|m| self.dir.text(m)).unwrap_or(Text { line: 12, ascent: 9, size: 9, ..Default::default() })).clone()
    }
    pub fn set_text(&self, lib: usize, num: u16, t: String) {
        self.text(lib, num);
        if let Some(e) = self.texts.borrow_mut().get_mut(&(lib, num)) { e.text = t }
    }

    pub fn image(&self, lib: usize, num: u16, cut: Cut) -> Option<Rc<Image>> {
        if let Some(i) = self.images.borrow().get(&(lib, num, cut)) { return i.clone() }
        let r = self.decode(lib, num, cut).map(Rc::new);
        self.images.borrow_mut().insert((lib, num, cut), r.clone());
        r
    }

    fn decode(&self, lib: usize, num: u16, cut: Cut) -> Option<Image> {
        let m = self.member(lib, num)?;
        if m.kind == kind::RICHTEXT {
            let (r, bg) = self.dir.rich_text(m)?;
            let px = if cut == Cut::Opaque { r.px.iter().map(|&p| 0xFF00_0000 | mix(bg, p)).collect() } else { r.px };
            return Some(Image { w: r.w, h: r.h, px });
        }
        let r = self.dir.bitmap(&self.dir.libs[lib], m).ok().filter(|r| r.w > 0 && r.h > 0)?;
        let mut img = Image { w: r.w, h: r.h, px: r.px.iter().map(|p| p | 0xFF00_0000).collect() };
        super::tweaks::patch(&self.name, &m.name, &mut img);
        let px = &mut img.px;
        match cut {
            Cut::Opaque => {}
            Cut::White => px.iter_mut().for_each(|p| if *p == !0 { *p = 0 }),
            Cut::Matte => {
                // only white connected to the border is transparent
                let (w, h) = (r.w, r.h);
                let mut st: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
                while let Some(i) = st.pop() {
                    if px[i] != !0 { continue }
                    px[i] = 0;
                    if i % w > 0 { st.push(i - 1) }
                    if i % w + 1 < w { st.push(i + 1) }
                    if i >= w { st.push(i - w) }
                    if i + w < w * h { st.push(i + w) }
                }
            }
        }
        Some(img)
    }

    pub fn sound(&self, lib: usize, num: u16) -> Option<Rc<Pcm>> {
        if let Some(s) = self.sounds.borrow().get(&(lib, num)) { return s.clone() }
        let r = self.member(lib, num).and_then(|m| self.dir.media(m, b"snd ")).and_then(audio::snd).map(Rc::new);
        self.sounds.borrow_mut().insert((lib, num), r.clone());
        r
    }
}

/// Blends `src` (with alpha) over `dst`.
pub fn mix(dst: u32, src: u32) -> u32 {
    let a = src >> 24;
    if a == 255 { return src & 0xFFFFFF }
    if a == 0 { return dst }
    let c = |s: u32| (((src >> s & 255) * a + (dst >> s & 255) * (255 - a)) / 255) << s;
    c(16) | c(8) | c(0)
}

/// Data root: `media` is the CD's MEDIA folder, `data` is the `extracted` folder.
pub struct Files {
    pub media: PathBuf,
    movies: PathBuf,
    decomp: PathBuf,
    /// Path relative to MEDIA in upper case, with `/`.
    index: HashMap<String, PathBuf>,
    names: HashMap<String, Vec<String>>,
}

impl Files {
    pub fn new(data: &Path) -> Result<Files, String> {
        let media = data.join("iso/MEDIA");
        director::load_palette(data)?;
        let mut f = Files { movies: data.join("movies"), decomp: data.join("decomp"), index: HashMap::new(), names: HashMap::new(), media: media.clone() };
        let mut stack = vec![(media, String::new())];
        while let Some((d, rel)) = stack.pop() {
            for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?.flatten() {
                let n = e.file_name().to_string_lossy().to_uppercase();
                if e.path().is_dir() { stack.push((e.path(), format!("{rel}{n}/"))) } else {
                    f.names.entry(n.clone()).or_default().push(format!("{rel}{n}"));
                    f.index.insert(format!("{rel}{n}"), e.path());
                }
            }
        }
        if f.index.is_empty() { return Err("the MEDIA folder is empty".into()) }
        Ok(f)
    }

    fn parts(path: &str) -> Vec<String> {
        path.split(['\\', '/', ':']).filter(|p| !p.is_empty()).map(|p| p.to_uppercase()).collect()
    }

    /// Translates one of the game's Windows paths. If the file is not there, it is looked up by name.
    pub fn find(&self, path: &str, near: &str) -> Option<PathBuf> {
        let p = Self::parts(path);
        if let Some(i) = p.iter().position(|x| x == "MEDIA") {
            let rel = p[i + 1..].join("/");
            if let Some(f) = self.index.get(&rel) { return Some(f.clone()) }
            // the original mixes .AIF and .WAV for the same sounds
            for (a, b) in [(".AIF", ".WAV"), (".WAV", ".AIF")] {
                if let Some(f) = rel.strip_suffix(a).and_then(|r| self.index.get(&format!("{r}{b}"))) { return Some(f.clone()) }
            }
        }
        let all = self.names.get(p.last()?)?;
        let best = all.iter().find(|x| !near.is_empty() && x.starts_with(&format!("{}/", near.to_uppercase()))).or(all.first())?;
        self.index.get(best).cloned()
    }

    /// (file, scripts folder, room) of a movie or cast.
    pub fn movie(&self, name: &str) -> Option<(PathBuf, PathBuf, String)> {
        let p = Self::parts(name);
        let last = p.last()?;
        let stem = last.split('.').next()?;
        let some = |file: &str, dec: &str, room: &str| Some((self.movies.join(file), self.decomp.join(dec), room.to_string()));
        match last.as_str() {
            "MAIN.CST" | "MAIN_ENG.CXT" | "DUMMY.CXT" => return some("Main_eng.cxt", "Main_eng_cxt", ""),
            "SHARED.CST" | "SHARED.CXT" => return some("MEDIA_SHARED.CXT", "MEDIA_SHARED_cxt", ""),
            _ => {}
        }
        match stem {
            "SC_ENG" => return some("sc_eng.dxr", "sc_eng", ""),
            "MAIN_ENG" => return some("Main_eng.dxr", "Main_eng", ""),
            _ => {}
        }
        let room = p.get(p.len().checked_sub(2)?)?;
        let full = format!("{room}_{stem}");
        let f = self.movies.join(format!("{full}.DXR"));
        f.is_file().then(|| (f, self.decomp.join(&full), room.clone()))
    }
}
