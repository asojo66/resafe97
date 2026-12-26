//! Composes the stage at twice the resolution.
use super::{qtvr::Kind, *};

#[derive(Clone)]
enum Src {
    Image(Rc<Image>),
    Video(usize),
    Qtvr(usize),
    Fill(u32),
}

/// A drawn item, compared with the previous picture to repaint only what changes.
#[derive(Clone)]
pub struct Item {
    src: Src,
    ver: u64,
    rect: [i32; 4],
    ink: u8,
}

impl PartialEq for Item {
    fn eq(&self, o: &Item) -> bool {
        self.ver == o.ver && self.rect == o.rect && self.ink == o.ink && match (&self.src, &o.src) {
            (Src::Image(a), Src::Image(b)) => Rc::ptr_eq(a, b),
            (Src::Video(a), Src::Video(b)) | (Src::Qtvr(a), Src::Qtvr(b)) => a == b,
            (Src::Fill(a), Src::Fill(b)) => a == b,
            _ => false,
        }
    }
}

pub struct TextImage {
    pub text: String,
    pub scroll: i32,
    pub img: Rc<Image>,
}

pub fn fonts() -> Vec<fontdue::Font> {
    let dir = std::env::var("WINDIR").unwrap_or("C:\\Windows".into());
    ["arial.ttf", "arialbd.ttf"].iter().filter_map(|f| {
        fontdue::Font::from_bytes(std::fs::read(format!("{dir}\\Fonts\\{f}")).ok()?, Default::default()).ok()
    }).collect()
}

const K: i32 = SCALE as i32;

impl Player {
    pub(super) fn update_stage(&mut self) {
        // the game's animation loops relied on how slow computers were in 1997
        let pace = if self.movie.name == "SWEEPER" { 0.0 } else { 0.008 };
        let left = self.last_update + pace - self.plat.now();
        if left > 0.0 { self.plat.wait(left) }
        self.last_update = self.plat.now();
        self.tick_videos();
        self.render();
        self.pump();
    }

    pub(super) fn transition_secs(&self, id: MemberId) -> f64 {
        self.member(id).map_or(0.0, |m| m.spec.get(4..6).map_or(0.0, |b| u16::from_be_bytes([b[0], b[1]]) as f64 / 1000.0))
    }

    fn items(&mut self) -> Vec<Item> {
        let mut v: Vec<Item> = vec![];
        let mut top: Vec<Item> = vec![];
        let mut vr: Vec<(usize, usize)> = self.qtvr_visible().into_iter().map(|i| {
            let r = self.qtvr(i).unwrap().rect;
            ((1..self.ch.len()).rev().find(|&c| self.ch[c].member.1 != 0 && self.rect(c) == r).unwrap_or(CHANNELS), i)
        }).collect();
        vr.sort();
        for c in 1..self.ch.len() {
            if let Some((item, over)) = self.item(c) {
                // direct-to-stage video covers the sprites, except those in the last channels
                if over { top.push(item) } else { if c == 46 { v.append(&mut top) } v.push(item) }
            }
            if c == 46 { v.append(&mut top) }
            for (_, i) in vr.iter().filter(|x| x.0 == c) {
                let Some(Instance::Qtvr(q)) = self.instances.get_mut(*i) else { continue };
                q.project();
                let r = q.rect.map(|x| x * K);
                let rect = match &q.kind {
                    Some(Kind::Obj { clip, .. }) => {
                        // centred in its slot, without distortion
                        let (w, h) = (clip.w as i32 * K, clip.h as i32 * K);
                        let (x, y) = ((r[0] + r[2] - w) / 2, (r[1] + r[3] - h) / 2);
                        [x, y, x + w, y + h]
                    }
                    _ => r,
                };
                v.push(Item { src: Src::Qtvr(*i), ver: q.ver, rect, ink: 0 });
            }
        }
        v.append(&mut top);
        v
    }

    fn item(&mut self, c: usize) -> Option<(Item, bool)> {
        let s = &self.ch[c];
        if !s.visible || s.member.1 == 0 || s.size.0 <= 0 || s.size.1 <= 0 { return None }
        let id = s.member;
        let (ink, size) = (s.ink, s.size);
        let m = self.member(id)?;
        let (kind_, flags) = (m.kind, m.spec.get(8..12).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])));
        let shape = (m.spec.get(14).copied().unwrap_or(0), m.spec.first().copied());
        let rect = self.rect(c).map(|x| x * K);
        let l = self.lib(id.0)?.clone();
        let mut over = false;
        let (src, ver) = match kind_ {
            kind::BITMAP | kind::RICHTEXT => {
                let cut = match ink { 8 => Cut::Matte, 1 | 36 => Cut::White, _ => Cut::Opaque };
                (Src::Image(l.file.image(l.index, id.1, cut)?), 0)
            }
            kind::VIDEO => {
                let v = self.ch[c].video.as_ref()?;
                v.reel.as_ref()?;
                over = flags & 0x20 != 0;
                (Src::Video(c), v.ver << 16 | id.1 as u64)
            }
            kind::SHAPE => if shape.0 == 0 { return None } else { (Src::Fill(crate::director::Dir::system_color(self.ch[c].color.0)), 0) },
            kind::TEXT | kind::BUTTON => (Src::Image(self.text_image(&l, id, size, ink)?), 0),
            _ => return None,
        };
        Some((Item { src, ver, rect, ink }, over))
    }

    /// Draws a text field with its scroll position.
    fn text_image(&mut self, l: &LibRef, id: MemberId, size: (i32, i32), ink: u8) -> Option<Rc<Image>> {
        let t = l.file.text(l.index, id.1);
        let scroll = self.scroll_top(id);
        let key = (Rc::as_ptr(&l.file) as usize, l.index, id.1, size);
        if let Some(c) = self.text_images.get(&key) {
            if c.text == t.text && c.scroll == scroll { return Some(c.img.clone()) }
        }
        let font = self.fonts.get(t.bold as usize).or(self.fonts.first())?;
        let px = t.size as f32 * 96.0 / 72.0 * SCALE as f32;
        let (w, h) = (size.0 as usize * SCALE, size.1 as usize * SCALE);
        let mut img = Image { w, h, px: vec![if matches!(ink, 0 | 2) { !0 } else { 0 }; w * h] };
        let adv = |c: char| font.metrics(c, px).advance_width;
        let mut lines: Vec<String> = vec![];
        for par in t.text.split('\r') {
            let mut cur = String::new();
            for word in par.split_inclusive(' ') {
                if !cur.is_empty() && (cur.clone() + word.trim_end()).chars().map(adv).sum::<f32>() > w as f32 { lines.push(std::mem::take(&mut cur)) }
                cur += word;
            }
            lines.push(cur);
        }
        for (n, line) in lines.iter().enumerate() {
            // 1.5 px lower it sits centred in the strip that marks the chosen object
            let base = (n as i32 * t.line - scroll + t.ascent) * K + 3;
            if base < 0 || base > h as i32 + px as i32 { continue }
            let mut x = 2.0 * K as f32 / 2.0;
            for ch in line.chars() {
                let (m, bits) = font.rasterize(ch, px);
                let (gx, gy) = (x.round() as i32 + m.xmin, base - m.ymin - m.height as i32);
                for (i, &a) in bits.iter().enumerate() {
                    let (px_, py) = (gx + (i % m.width) as i32, gy + (i / m.width) as i32);
                    if a == 0 || px_ < 0 || py < 0 || px_ >= w as i32 || py >= h as i32 { continue }
                    let d = &mut img.px[py as usize * w + px_ as usize];
                    *d = if *d >> 24 == 255 { 0xFF00_0000 | mix(*d, (a as u32) << 24 | t.color) } else { (a as u32).max(*d >> 24) << 24 | t.color };
                }
                x += m.advance_width;
            }
        }
        let img = Rc::new(img);
        self.text_images.insert(key, TextImage { text: t.text, scroll, img: img.clone() });
        Some(img)
    }

    /// Recomposes whatever has changed since the last time.
    pub(super) fn render(&mut self) {
        let items = self.items();
        let fade = std::mem::take(&mut self.transition);
        if items == self.drawn { return }
        let mut d = [i32::MAX, i32::MAX, 0, 0];
        let mut grow = |r: &[i32; 4]| d = [d[0].min(r[0]), d[1].min(r[1]), d[2].max(r[2]), d[3].max(r[3])];
        for i in 0..items.len().max(self.drawn.len()) {
            let (a, b) = (items.get(i), self.drawn.get(i));
            if a != b { a.into_iter().chain(b).for_each(|x| grow(&x.rect)) }
        }
        let d = [d[0].max(0), d[1].max(0), d[2].min(WIN.0 as i32), d[3].min(WIN.1 as i32)];
        let old = (fade > 0.0 && !self.fading).then(|| self.fb.clone());
        if d[0] < d[2] && d[1] < d[3] {
            let mut fb = std::mem::take(&mut self.fb);
            for y in d[1]..d[3] { fb[y as usize * WIN.0..][d[0] as usize..d[2] as usize].fill(0) }
            for i in &items { self.draw(&mut fb, i, d) }
            self.fb = fb;
            self.changed = true;
        }
        self.drawn = items;
        if let Some(old) = old { self.crossfade(old, fade) }
    }

    fn crossfade(&mut self, old: Vec<u32>, secs: f64) {
        let (new, start) = (self.fb.clone(), self.plat.now());
        self.fading = true;
        while !self.abort {
            let t = (self.plat.now() - start) / secs;
            if t >= 1.0 { break }
            let a = (t * 255.0) as u32;
            for ((d, o), n) in self.fb.iter_mut().zip(&old).zip(&new) { *d = if o == n { *n } else { mix(*o, a << 24 | n & 0xFFFFFF) } }
            self.changed = true;
            self.pump();
            self.plat.wait(0.004);
        }
        self.fading = false;
        self.fb = new;
        self.changed = true;
    }

    fn draw(&self, fb: &mut [u32], it: &Item, clip: [i32; 4]) {
        let r = it.rect;
        let c = [r[0].max(clip[0]), r[1].max(clip[1]), r[2].min(clip[2]), r[3].min(clip[3])];
        if c[0] >= c[2] || c[1] >= c[3] { return }
        let (w, h, px, opaque): (usize, usize, &[u32], bool) = match &it.src {
            Src::Fill(col) => {
                for y in c[1]..c[3] { fb[y as usize * WIN.0..][c[0] as usize..c[2] as usize].fill(*col) }
                return;
            }
            Src::Image(i) => (i.w, i.h, &i.px, false),
            Src::Video(n) => match self.ch[*n].video.as_ref().and_then(|v| Some((v, v.reel.as_ref()?))) { Some((v, r)) => (v.clip.w, v.clip.h, r.pixels(), true), None => return },
            Src::Qtvr(n) => match self.qtvr(*n) {
                Some(q) => match &q.kind { Some(Kind::Obj { clip, reel, .. }) => (clip.w, clip.h, reel.pixels(), true), _ => { let (w, h) = q.size(); (w, h, &q.buf, true) } },
                None => return,
            },
        };
        if w == 0 || h == 0 || px.len() < w * h { return }
        let (rw, rh) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
        let cols: Vec<usize> = (c[0]..c[2]).map(|x| (x - r[0]) as usize * w / rw).collect();
        for y in c[1]..c[3] {
            let src = &px[(y - r[1]) as usize * h / rh * w..][..w];
            let dst = &mut fb[y as usize * WIN.0..][c[0] as usize..c[2] as usize];
            match (opaque, it.ink) {
                (true, _) => for (d, &x) in dst.iter_mut().zip(&cols) { *d = src[x] & 0xFFFFFF },
                (_, 2) => for (d, &x) in dst.iter_mut().zip(&cols) { *d ^= !src[x] & 0xFFFFFF },
                (_, 3) => for (d, &x) in dst.iter_mut().zip(&cols) { if src[x] & 0xFFFFFF == 0 { *d = 0xFFFFFF } },
                _ => for (d, &x) in dst.iter_mut().zip(&cols) { *d = mix(*d, src[x]) },
            }
        }
    }
}
