//! QuickTime video: codecs, timeline with edits and soundtrack.
use crate::{audio::Pcm, cinepak::Cinepak, mov::*};
use std::{path::Path, rc::Rc};

enum Codec {
    Cvid(Cinepak),
    Rpza,
    Rle(usize),
    Jpeg,
}

pub struct Decoder {
    codec: Codec,
    w: usize,
    h: usize,
    px: Vec<u32>,
}

fn rgb555(c: u16) -> u32 {
    let x = |s: u32| { let v = c as u32 >> s & 31; v << 3 | v >> 2 };
    x(10) << 16 | x(5) << 8 | x(0)
}

impl Decoder {
    pub fn new(desc: &[u8]) -> Result<Decoder, String> {
        let bad = "truncated video description";
        let (w, h) = (u16be(desc, 32).ok_or(bad)? as usize, u16be(desc, 34).ok_or(bad)? as usize);
        let codec = match desc.get(4..8).ok_or(bad)? {
            b"cvid" => Codec::Cvid(Cinepak::new(w, h)),
            b"rpza" => Codec::Rpza,
            b"rle " => Codec::Rle(u16be(desc, 82).ok_or(bad)? as usize),
            b"jpeg" => Codec::Jpeg,
            c => return Err(format!("codec {:?} not supported", String::from_utf8_lossy(c))),
        };
        Ok(Decoder { codec, w, h, px: vec![0; w * h] })
    }

    pub fn pixels(&self) -> &[u32] {
        if let Codec::Cvid(c) = &self.codec { &c.pixels } else { &self.px }
    }

    pub fn decode(&mut self, d: &[u8]) -> Result<(), String> {
        match &mut self.codec {
            Codec::Cvid(c) => c.decode(d),
            Codec::Rpza => rpza(d, self.w, self.h, &mut self.px).ok_or("rpza: truncated data".into()),
            Codec::Rle(depth) => rle(d, *depth, self.w, self.h, &mut self.px).ok_or("rle: truncated data".into()),
            Codec::Jpeg => {
                let mut j = jpeg_decoder::Decoder::new(d);
                let b = j.decode().map_err(|e| format!("jpeg: {e}"))?;
                let i = j.info().ok_or("jpeg: no header")?;
                let n = b.len() / (i.width as usize * i.height as usize);
                for y in 0..self.h.min(i.height as usize) {
                    for x in 0..self.w.min(i.width as usize) {
                        let p = &b[(y * i.width as usize + x) * n..];
                        self.px[y * self.w + x] = if n >= 3 { (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32 } else { p[0] as u32 * 0x010101 };
                    }
                }
                Ok(())
            }
        }
    }
}

/// Apple Video: 4x4 blocks with 1, 4 or 16 colours of 15 bits.
fn rpza(d: &[u8], w: usize, h: usize, px: &mut [u32]) -> Option<()> {
    let bw = w.div_ceil(4);
    let total = bw * h.div_ceil(4);
    let (mut p, mut n) = (4, 0);
    let put = |px: &mut [u32], n: usize, c: &dyn Fn(usize) -> u16| {
        let (bx, by) = (n % bw * 4, n / bw * 4);
        for i in 0..16 {
            let (x, y) = (bx + i % 4, by + i / 4);
            if x < w && y < h { px[y * w + x] = rgb555(c(i)) }
        }
    };
    while n < total && p < d.len() {
        let op = d[p];
        p += 1;
        let run = ((op & 31) as usize + 1).min(total - n);
        let four = |a: u16, b: u16| {
            let mix = |f: u32, g: u32| [10, 5, 0].iter().fold(0u16, |o, s| o | ((((a as u32 >> s & 31) * f + (b as u32 >> s & 31) * g) >> 5) as u16) << s);
            [b, mix(11, 21), mix(21, 11), a]
        };
        if op & 0x80 == 0 {
            // no opcode: the first colour has already begun; the high bit of the next one tells 4 from 16 colours
            let a = (op as u16) << 8 | *d.get(p)? as u16;
            p += 1;
            if d.get(p)? & 0x80 != 0 {
                let c = four(a, u16be(d, p)?);
                let idx = d.get(p + 2..p + 6)?;
                p += 6;
                put(px, n, &|i| c[(idx[i / 4] >> (6 - 2 * (i % 4)) & 3) as usize]);
            } else {
                let mut c = [a; 16];
                for e in &mut c[1..] { *e = u16be(d, p)?; p += 2 }
                put(px, n, &|i| c[i]);
            }
            n += 1;
            continue;
        }
        match op & 0xE0 {
            0x80 => n += run,
            0xA0 => {
                let c = u16be(d, p)?;
                p += 2;
                for _ in 0..run { put(px, n, &|_| c); n += 1 }
            }
            0xC0 => {
                let c = four(u16be(d, p)?, u16be(d, p + 2)?);
                p += 4;
                for _ in 0..run {
                    let idx = d.get(p..p + 4)?;
                    p += 4;
                    put(px, n, &|i| c[(idx[i / 4] >> (6 - 2 * (i % 4)) & 3) as usize]);
                    n += 1;
                }
            }
            _ => return None,
        }
    }
    Some(())
}

/// Apple Animation (RLE) at 16, 24 or 32 bits.
fn rle(d: &[u8], depth: usize, w: usize, h: usize, px: &mut [u32]) -> Option<()> {
    if d.len() < 8 { return Some(()) } // frame identical to the previous one
    let (mut y, mut lines, mut p) = (0, h, 6);
    if u16be(d, 4)? & 8 != 0 {
        y = u16be(d, 6)? as usize;
        lines = u16be(d, 10)? as usize;
        p = 14;
    }
    let bytes = match depth { 16 => 2, 24 => 3, 32 => 4, _ => return None };
    let get = |p: usize| -> Option<u32> {
        let b = d.get(p..p + bytes)?;
        Some(match bytes {
            2 => rgb555(u16::from_be_bytes([b[0], b[1]])),
            3 => u32::from_be_bytes([0, b[0], b[1], b[2]]),
            _ => u32::from_be_bytes([0, b[1], b[2], b[3]]),
        })
    };
    for _ in 0..lines {
        let skip = *d.get(p)? as usize;
        if skip == 0 { break }
        p += 1;
        let mut x = skip - 1;
        loop {
            let c = *d.get(p)? as i8;
            p += 1;
            match c {
                -1 => break,
                0 => { x += (*d.get(p)? as usize).saturating_sub(1); p += 1 }
                c => {
                    for i in 0..c.unsigned_abs() as usize {
                        let v = get(if c < 0 { p } else { p + i * bytes })?;
                        if x < w && y < h { px[y * w + x] = v }
                        x += 1;
                    }
                    p += if c < 0 { bytes } else { c as usize * bytes };
                }
            }
        }
        y += 1;
    }
    Some(())
}

/// An open movie: everything in seconds unless stated otherwise.
pub struct Clip {
    mov: Mov,
    video: Option<usize>,
    pub w: usize,
    pub h: usize,
    pub duration: f64,
    pub sound: Option<Rc<Pcm>>,
}

/// Decoding state over a `Clip`.
pub struct Reel {
    dec: Decoder,
    last: Option<usize>,
}

impl Clip {
    pub fn open(path: &Path) -> Result<Clip, String> {
        let mov = Mov::open(path)?;
        let video = mov.tracks.iter().position(|t| &t.handler == b"vide");
        let (w, h) = video.map_or((0, 0), |i| { let d = &mov.tracks[i].desc; (u16be(d, 32).unwrap_or(0) as usize, u16be(d, 34).unwrap_or(0) as usize) });
        let duration = mov.duration as f64 / mov.scale as f64;
        let sound = soundtrack(&mov, duration).map(Rc::new);
        Ok(Clip { mov, video, w, h, duration, sound })
    }

    pub fn reel(&self) -> Result<Option<Reel>, String> {
        self.video.map(|i| Ok(Reel { dec: Decoder::new(&self.mov.tracks[i].desc)?, last: None })).transpose()
    }

    pub fn frames(&self) -> usize {
        self.video.map_or(0, |i| self.mov.tracks[i].samples.len())
    }

    /// Video sample visible at time `t`.
    pub fn sample_at(&self, t: f64) -> usize {
        let Some(i) = self.video else { return 0 };
        let tr = &self.mov.tracks[i];
        // at the exact end the last frame is shown
        let t = t.clamp(0.0, (self.duration - 1e-4).max(0.0));
        let mut media = t;
        if !tr.edits.is_empty() {
            let (mut start, ms) = (0.0, self.mov.scale as f64);
            for (n, &(dur, at)) in tr.edits.iter().enumerate() {
                let len = dur as f64 / ms;
                if at >= 0 { media = at as f64 / tr.scale as f64 + (t - start).clamp(0.0, (len - 1e-4).max(0.0)) }
                if t < start + len || n + 1 == tr.edits.len() { break }
                start += len;
            }
        }
        let tick = (media * tr.scale as f64 + 1e-6) as u32;
        let k = if tr.times.is_empty() { tick as usize } else { tr.times.partition_point(|&s| s <= tick).saturating_sub(1) };
        k.min(tr.samples.len().saturating_sub(1))
    }

    /// Takes `r` to sample `k`. Returns whether the picture has changed.
    pub fn seek(&self, r: &mut Reel, k: usize) -> Result<bool, String> {
        let Some(i) = self.video else { return Ok(false) };
        let tr = &self.mov.tracks[i];
        if r.last == Some(k) || tr.samples.is_empty() { return Ok(false) }
        let key = if tr.sync.is_empty() { k } else { tr.sync.iter().rev().copied().find(|&s| s <= k).unwrap_or(0) };
        let from = match r.last { Some(l) if l < k && l + 1 > key => l + 1, _ => key };
        for n in from..=k { r.dec.decode(self.mov.sample(tr, n)?)? }
        r.last = Some(k);
        Ok(true)
    }

    /// `NAVG`: metadata of an object movie.
    pub fn navg(&self) -> Option<Navg> {
        let d = &self.mov.data;
        let p = d.windows(4).position(|w| w == b"NAVG")? + 4;
        let f = |i: usize| Some(u32be(d, p + 16 + i * 4)? as i32 as f64 / 65536.0);
        Some(Navg {
            cols: (u16be(d, p + 2)? as usize).max(1), rows: (u16be(d, p + 4)? as usize).max(1),
            fov: f(0)?, h: (f(1)?, f(2)?), v: (f(4)?, f(3)?), start: (f(5)?, f(6)?),
        })
    }
}

impl Reel {
    pub fn pixels(&self) -> &[u32] { self.dec.pixels() }
}

#[derive(Clone, Copy, Debug)]
pub struct Navg {
    pub cols: usize,
    pub rows: usize,
    /// Degrees covered by a drag from side to side.
    pub fov: f64,
    pub h: (f64, f64),
    /// (top row, bottom row)
    pub v: (f64, f64),
    pub start: (f64, f64),
}

impl Navg {
    pub fn wraps(&self) -> bool { self.h.1 - self.h.0 >= 359.9 }
    pub fn clamp(&self, h: f64, v: f64) -> (f64, f64) {
        let lim = |x: f64, (a, b): (f64, f64)| x.clamp(a.min(b), a.max(b));
        (if self.wraps() { h.rem_euclid(360.0) } else { lim(h, self.h) }, lim(v, self.v))
    }
    pub fn index(&self, h: f64, v: f64) -> usize {
        let part = |x: f64, (a, b): (f64, f64), n: f64| if a == b { 0.0 } else { (x - a) / (b - a) * n };
        let c = if self.wraps() { part(h, self.h, self.cols as f64).round() as usize % self.cols } else { (part(h, self.h, self.cols as f64 - 1.0).round() as usize).min(self.cols - 1) };
        let r = (part(v, self.v, self.rows as f64 - 1.0).round() as usize).min(self.rows - 1);
        r * self.cols + c
    }
}

/// Mixes the sound tracks applying the edits.
fn soundtrack(m: &Mov, duration: f64) -> Option<Pcm> {
    let mut out: Option<Pcm> = None;
    for t in m.tracks.iter().filter(|t| &t.handler == b"soun") {
        let ch = u16be(&t.desc, 24)?.max(1);
        let bits = u16be(&t.desc, 26)?;
        let rate = (u32be(&t.desc, 32)? >> 16).max(1);
        let pcm = pcm_of(m, t, ch as usize, bits)?;
        let mut o = out.take().unwrap_or(Pcm { channels: ch, rate, samples: vec![0.0; (duration * rate as f64) as usize * ch as usize] });
        if o.rate != rate || o.channels != ch { out = Some(o); continue }
        let whole = [(m.duration, 0)];
        let edits: &[(u32, i32)] = if t.edits.is_empty() { &whole } else { &t.edits };
        let mut at = 0.0;
        for &(dur, src) in edits {
            let len = dur as f64 / m.scale as f64;
            if src >= 0 {
                let c = ch as usize;
                let (a, b) = ((at * rate as f64) as usize * c, (src as f64 / t.scale as f64 * rate as f64) as usize * c);
                for i in 0..(len * rate as f64) as usize * c {
                    match (o.samples.get_mut(a + i), pcm.get(b + i)) { (Some(d), Some(s)) => *d = (*d + s).clamp(-1.0, 1.0), _ => break }
                }
            }
            at += len;
        }
        out = Some(o);
    }
    out
}

fn pcm_of(m: &Mov, t: &Track, ch: usize, bits: u16) -> Option<Vec<f32>> {
    // Audio samples are contiguous within a chunk: they are joined and decoded at once.
    let ima = &t.codec == b"ima4";
    let frame = if ima { 34 * ch } else { ch * (bits as usize / 8).max(1) };
    let mut data = vec![];
    for &(start, count) in &t.chunks {
        let n = if ima { count / 64 } else { count } * frame;
        data.extend_from_slice(m.data.get(start..(start + n).min(m.data.len()))?);
    }
    Some(match &t.codec {
        b"ima4" => crate::ima4::decode(&data, ch),
        b"twos" if bits == 16 => data.chunks_exact(2).map(|c| i16::from_be_bytes([c[0], c[1]]) as f32 / 32768.0).collect(),
        b"twos" => data.iter().map(|&s| s as i8 as f32 / 128.0).collect(),
        b"raw " => data.iter().map(|&s| (s as f32 - 128.0) / 128.0).collect(),
        _ => return None,
    })
}
