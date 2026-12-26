//! Director 5 RIFX container: chunks, casts, bitmaps, score and labels.
use crate::mov::{u16be, u32be};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

/// "System - Win" palette. Not part of the code: `tools/prepare.py` takes it from the game's executable.
static SYSTEM_WIN: OnceLock<Vec<u32>> = OnceLock::new();

/// Reads `system_win.pal` from the data folder. Must be called before decoding 8-bit bitmaps.
pub fn load_palette(data: &Path) -> Result<(), String> {
    let f = data.join("system_win.pal");
    let raw = std::fs::read(&f).map_err(|e| format!("{}: {e}. Run tools/prepare.py again", f.display()))?;
    if raw.len() != 768 { return Err(format!("{}: expected 768 bytes", f.display())) }
    SYSTEM_WIN.get_or_init(|| raw.chunks_exact(3).map(|e| u32::from_be_bytes([0, e[0], e[1], e[2]])).collect());
    Ok(())
}

/// "System - Mac" palette: a 6x6x6 cube without black, four ramps (red, green, blue and grey) and black.
fn system_mac() -> Vec<u32> {
    let cube = [255u32, 204, 153, 102, 51, 0];
    let mut p: Vec<u32> = (0..215).map(|i| cube[i / 36] << 16 | cube[i / 6 % 6] << 8 | cube[i % 6]).collect();
    for m in [0x010000, 0x000100, 0x000001, 0x010101] {
        p.extend([0xEE, 0xDD, 0xBB, 0xAA, 0x88, 0x77, 0x55, 0x44, 0x22, 0x11].map(|v: u32| v * m));
    }
    p.push(0);
    p
}

fn system_win() -> Vec<u32> { SYSTEM_WIN.get().cloned().unwrap_or_else(system_mac) }

pub struct Rgba {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct BitmapInfo {
    pub pitch: usize,
    pub w: usize,
    pub h: usize,
    /// Registration point relative to the top-left corner (x, y).
    pub reg: (i32, i32),
    pub bpp: u8,
    pub clut: i16,
}

#[derive(Clone, Debug)]
pub struct Member {
    pub num: u16,
    pub name: String,
    pub kind: u32,
    pub bitmap: Option<BitmapInfo>,
    /// Natural size (width, height).
    pub size: (i32, i32),
    /// Data specific to the member type.
    pub spec: Vec<u8>,
    pub flags: u32,
    /// Linked file (folder, name).
    pub file: (String, String),
    chunk: usize,
}

/// Member types (`Member::kind`).
pub mod kind {
    pub const BITMAP: u32 = 1;
    pub const TEXT: u32 = 3;
    pub const SOUND: u32 = 6;
    pub const BUTTON: u32 = 7;
    pub const SHAPE: u32 = 8;
    pub const VIDEO: u32 = 10;
    pub const TRANSITION: u32 = 14;
    pub const RICHTEXT: u32 = 12;
}

/// Text of a field with the style of its first run.
#[derive(Clone, Debug, Default)]
pub struct Text {
    pub text: String,
    pub line: i32,
    pub ascent: i32,
    pub size: i32,
    pub bold: bool,
    pub color: u32,
}

pub struct CastLib {
    pub name: String,
    pub path: String,
    pub members: Vec<Member>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sprite {
    pub kind: u8,
    pub ink: u8,
    pub lib: u16,
    pub member: u16,
    pub script: (u16, u16),
    pub x: i16,
    pub y: i16,
    pub w: u16,
    pub h: u16,
    pub stretch: bool,
    /// It leaves its picture behind when it moves.
    pub trails: bool,
    /// Foreground and background colour indices.
    pub color: (u8, u8),
}

/// Special channels of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Special {
    pub script: (u16, u16),
    pub sound: [(u16, u16); 2],
    pub transition: (u16, u16),
    pub tempo: u8,
}

#[derive(Default)]
pub struct Score {
    /// `frames[f][channel - 1]`
    pub frames: Vec<Vec<Sprite>>,
    pub special: Vec<Special>,
}

pub struct Dir {
    data: Vec<u8>,
    chunks: Vec<([u8; 4], usize, usize)>,
    key: HashMap<(u32, [u8; 4]), usize>,
    pub libs: Vec<CastLib>,
    pub score: Score,
    pub labels: Vec<(u16, String)>,
    /// Default frames per second.
    pub fps: u16,
}

fn i16be(d: &[u8], o: usize) -> Option<i16> {
    u16be(d, o).map(|v| v as i16)
}

fn pstr(d: &[u8]) -> String {
    let n = d.first().map_or(0, |&n| n as usize);
    d.get(1..1 + n).unwrap_or(&[]).iter().map(|&c| c as char).collect()
}

/// Lists with an offset table (`MCsL` and the info area of `CASt`).
fn items(d: &[u8], table: usize) -> Option<Vec<&[u8]>> {
    let n = u16be(d, table)? as usize;
    let base = table + 2 + n * 4 + 4;
    let end = u32be(d, table + 2 + n * 4)? as usize;
    let off = |i: usize| if i < n { u32be(d, table + 2 + i * 4).map(|v| v as usize) } else { Some(end) };
    (0..n).map(|i| d.get(base + off(i)?..base + off(i + 1)?)).collect()
}

impl Dir {
    pub fn open(path: &Path) -> Result<Dir, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(data).ok_or_else(|| format!("{}: not a valid Director movie", path.display()))
    }

    fn parse(data: Vec<u8>) -> Option<Dir> {
        let le = match data.get(..4)? { b"XFIR" => true, b"RIFX" => false, _ => return None };
        let g32 = |o: usize| u32be(&data, o).map(|v| if le { v.swap_bytes() } else { v } as usize);
        let g16 = |o: usize| u16be(&data, o).map(|v| if le { v.swap_bytes() } else { v } as usize);
        let tag = |o: usize| -> Option<[u8; 4]> {
            let mut t: [u8; 4] = data.get(o..o + 4)?.try_into().ok()?;
            if le { t.reverse() }
            Some(t)
        };
        let mm = g32(24)?;
        if &tag(mm)? != b"mmap" { return None }
        let (hl, el, used) = (g16(mm + 8)?, g16(mm + 10)?, g32(mm + 16)?);
        let chunks = (0..used).map(|i| {
            let o = mm + 8 + hl + i * el;
            Some((tag(o)?, g32(o + 8)? + 8, g32(o + 4)?))
        }).collect::<Option<Vec<_>>>()?;

        let mut key = HashMap::new();
        let &(_, k, _) = chunks.iter().find(|c| &c.0 == b"KEY*")?;
        for i in 0..g32(k + 8)? {
            let o = k + 12 + i * 12;
            key.insert((g32(o + 4)? as u32, tag(o + 8)?), g32(o)?);
        }
        let mut dir = Dir { data, chunks, key, libs: vec![], score: Score::default(), labels: vec![], fps: 15 };
        dir.libs = dir.read_libs()?;
        if let Some(f) = dir.first(b"VWCF").and_then(|d| u16be(d, 54)).filter(|f| *f > 0) { dir.fps = f }
        if let Some(d) = dir.first(b"VWSC") { dir.score = score(d)? }
        if let Some(d) = dir.first(b"VWLB") { dir.labels = labels(d)? }
        Some(dir)
    }

    pub fn chunk(&self, i: usize) -> &[u8] {
        let (_, o, n) = self.chunks[i];
        self.data.get(o..o + n).unwrap_or(&[])
    }

    fn first(&self, t: &[u8; 4]) -> Option<&[u8]> {
        self.chunks.iter().position(|c| &c.0 == t).map(|i| self.chunk(i))
    }

    fn read_libs(&self) -> Option<Vec<CastLib>> {
        let mut specs = vec![];
        if let Some(d) = self.first(b"MCsL") {
            let (table, count, per) = (u32be(d, 0)? as usize, u16be(d, 6)? as usize, u16be(d, 8)? as usize);
            let it = items(d, table)?;
            for i in 0..count {
                let g = |k: usize| it.get(i * per + k).copied().unwrap_or(&[]);
                let range = g(4);
                specs.push((pstr(g(1)), pstr(g(2)), u16be(range, 0).unwrap_or(1), u32be(range, 4).unwrap_or(0)));
            }
        } else {
            let min = self.first(b"VWCF").and_then(|d| u16be(d, 12)).unwrap_or(1);
            specs.push(("Internal".into(), String::new(), min, 1024));
        }
        Some(specs.into_iter().map(|(name, path, min, id)| {
            let table = self.key.get(&(id, *b"CAS*")).map(|&i| self.chunk(i)).unwrap_or(&[]);
            let members = (0..table.len() / 4).filter_map(|i| {
                let c = u32be(table, i * 4)? as usize;
                if c == 0 { return None }
                self.member(c, min + i as u16)
            }).collect();
            CastLib { name, path, members }
        }).collect())
    }

    fn member(&self, chunk: usize, num: u16) -> Option<Member> {
        let d = self.chunk(chunk);
        let (kind, il, sl) = (u32be(d, 0)?, u32be(d, 4)? as usize, u32be(d, 8)? as usize);
        let info = d.get(12..12 + il)?;
        let it = u32be(info, 0).and_then(|t| items(info, t as usize)).unwrap_or_default();
        let text = |i: usize| it.get(i).map(|s| pstr(s)).unwrap_or_default();
        let (name, file) = (text(1), (text(2), text(3)));
        let flags = u32be(info, 12).unwrap_or(0);
        let s = d.get(12 + il..12 + il + sl)?;
        let bitmap = if kind == 1 {
            let (t, l, b, r) = (i16be(s, 2)?, i16be(s, 4)?, i16be(s, 6)?, i16be(s, 8)?);
            Some(BitmapInfo {
                pitch: (u16be(s, 0)? & 0x7FFF) as usize,
                w: (r - l).max(0) as usize,
                h: (b - t).max(0) as usize,
                reg: ((i16be(s, 20)? - l) as i32, (i16be(s, 18)? - t) as i32),
                bpp: s.get(23).copied().unwrap_or(1),
                clut: i16be(s, 26).unwrap_or(0),
            })
        } else { None };
        let at = match kind { kind::TEXT | kind::BUTTON => 14, kind::SHAPE => 2, _ => 0 };
        let r = |i: usize| i16be(s, at + i).unwrap_or(0) as i32;
        let size = match &bitmap { Some(b) => (b.w as i32, b.h as i32), _ => (r(6) - r(2), r(4) - r(0)) };
        Some(Member { num, name, kind, bitmap, size, spec: s.to_vec(), flags, file, chunk })
    }

    /// Text and style of a field (`STXT`).
    pub fn text(&self, m: &Member) -> Option<Text> {
        let d = self.media(m, b"STXT")?;
        let n = u32be(d, 4)? as usize;
        let text = d.get(12..12 + n)?.iter().map(|&c| c as char).collect();
        let f = 12 + n;
        if u16be(d, f).unwrap_or(0) == 0 { return Some(Text { text, line: 12, ascent: 9, size: 9, ..Default::default() }) }
        let g = |o: usize| u16be(d, f + 2 + o).unwrap_or(0);
        let color = (g(14) as u32 >> 8) << 16 | (g(16) as u32 >> 8) << 8 | g(18) as u32 >> 8;
        Some(Text { text, line: g(4) as i32, ascent: g(6) as i32, size: g(12) as i32, bold: g(10) >> 8 & 1 != 0, color })
    }

    /// Rich text already drawn by Director (`RTE2`): pixels with alpha, and the background colour.
    pub fn rich_text(&self, m: &Member) -> Option<(Rgba, u32)> {
        let d = self.media(m, b"RTE2")?;
        let (w, h, bpp) = (u16be(d, 0)? as usize, u16be(d, 2)? as usize, u16be(d, 4)?);
        let s = &m.spec;
        let mut color = u32::from_be_bytes([0, *s.get(25)?, *s.get(26)?, *s.get(27)?]);
        let bg = u32::from_be_bytes([0, *s.get(28)?, *s.get(30)?, *s.get(32)?]);
        let max = (1u32 << bpp) - 1;
        let mut px = vec![0u32; w * h];
        let mut p = 6;
        for y in 0..h {
            let mut x = 0;
            while x < w {
                let Some(&c) = d.get(p) else { return Some((Rgba { w, h, px }, bg)) };
                p += 1;
                if c == 0x1F {
                    color = u32::from_be_bytes([0, *d.get(p)?, *d.get(p + 1)?, *d.get(p + 2)?]);
                    p += 3;
                    continue;
                }
                let mut run = 1;
                if c == 0 || c as u32 == max {
                    run = *d.get(p)? as usize;
                    p += 1;
                    if run == 0 && c == 0 { break }
                }
                let v = (c as u32 * 255 / max).min(255) << 24 | color;
                for _ in 0..run.min(w - x) { px[y * w + x] = v; x += 1 }
            }
        }
        Some((Rgba { w, h, px }, bg))
    }

    /// Palette used by the foreground and background colours of sprites.
    pub fn system_color(i: u8) -> u32 {
        system_win()[i as usize]
    }

    /// Data chunk (BITD, `snd `, CLUT...) that belongs to a member.
    pub fn media(&self, m: &Member, t: &[u8; 4]) -> Option<&[u8]> {
        self.key.get(&(m.chunk as u32, *t)).map(|&i| self.chunk(i))
    }

    pub fn bitmap(&self, lib: &CastLib, m: &Member) -> Result<Rgba, String> {
        let b = m.bitmap.as_ref().ok_or("not a bitmap")?;
        let src = self.media(m, b"BITD").ok_or("no BITD")?;
        let d = unpack(src, b.pitch * b.h);
        // only compressed rows split the pixels into byte planes
        let raw = src.len() >= b.pitch * b.h;
        let pal = if b.bpp <= 8 { self.palette(lib, b) } else { vec![] };
        let mut px = vec![0u32; b.w * b.h];
        for y in 0..b.h {
            let row = &d[y * b.pitch..(y + 1) * b.pitch];
            let at = |i: usize| row.get(i).copied().unwrap_or(0) as u32;
            for x in 0..b.w {
                px[y * b.w + x] = match b.bpp {
                    1 => if at(x / 8) >> (7 - x % 8) & 1 != 0 { 0 } else { 0xFFFFFF },
                    4 => pal[(at(x / 2) >> (4 * (1 - x % 2)) & 15) as usize],
                    8 => pal[at(x) as usize],
                    16 | 32 if raw => {
                        if b.bpp == 32 { at(4 * x + 1) << 16 | at(4 * x + 2) << 8 | at(4 * x + 3) } else { rgb555(at(2 * x) << 8 | at(2 * x + 1)) }
                    }
                    16 => {
                        // all the high bytes of the row first, then the low ones
                        rgb555(at(x) << 8 | at(b.pitch / 2 + x))
                    }
                    32 => { let p = b.pitch / 4; at(p + x) << 16 | at(2 * p + x) << 8 | at(3 * p + x) }
                    n => return Err(format!("{n} bpp not supported")),
                };
            }
        }
        Ok(Rgba { w: b.w, h: b.h, px })
    }

    fn palette(&self, lib: &CastLib, b: &BitmapInfo) -> Vec<u32> {
        if b.clut > 0 {
            if let Some(c) = lib.members.iter().find(|m| m.num == b.clut as u16).and_then(|m| self.media(m, b"CLUT")) {
                let mut p: Vec<u32> = c.chunks_exact(6).map(|e| (e[0] as u32) << 16 | (e[2] as u32) << 8 | e[4] as u32).collect();
                p.resize(256, 0);
                return p;
            }
        }
        if b.clut <= -100 { system_win() } else { system_mac() }
    }
}

fn rgb555(v: u32) -> u32 {
    let c = |s: u32| { let c = v >> s & 31; c << 3 | c >> 2 };
    c(10) << 16 | c(5) << 8 | c(0)
}

/// PackBits; a chunk that already has the final size is stored uncompressed.
fn unpack(s: &[u8], want: usize) -> Vec<u8> {
    let mut o = Vec::with_capacity(want);
    if s.len() >= want {
        o.extend_from_slice(&s[..want]);
        return o;
    }
    let mut i = 0;
    while i < s.len() && o.len() < want {
        let n = s[i] as usize;
        i += 1;
        if n < 128 {
            o.extend_from_slice(&s[i.min(s.len())..(i + n + 1).min(s.len())]);
            i += n + 1;
        } else if n > 128 {
            let Some(&v) = s.get(i) else { break };
            o.resize(o.len() + 257 - n, v);
            i += 1;
        }
    }
    o.resize(want, 0);
    o
}

fn score(d: &[u8]) -> Option<Score> {
    let (end, mut p) = ((u32be(d, 0)? as usize).min(d.len()), u32be(d, 4)? as usize);
    let (rec, ch) = (u16be(d, 14)? as usize, u16be(d, 16)? as usize);
    if rec != 24 || ch < 2 { return None }
    let mut buf = vec![0u8; rec * ch];
    let (mut frames, mut special) = (vec![], vec![]);
    while p + 2 <= end {
        let n = u16be(d, p)? as usize;
        if n < 2 { break }
        let (mut q, stop) = (p + 2, (p + n).min(end));
        while q + 4 <= stop {
            let (len, off) = (u16be(d, q)? as usize, u16be(d, q + 2)? as usize);
            buf.get_mut(off..off + len)?.copy_from_slice(d.get(q + 4..q + 4 + len)?);
            q += 4 + len;
        }
        let b = |o| u16be(&buf, o).unwrap();
        special.push(Special { script: (b(0), b(2)), sound: [(b(4), b(6)), (b(8), b(10))], transition: (b(12), b(14)), tempo: buf[21] });
        // the first two records are the special channels (tempo, script, sound...)
        frames.push(buf.chunks_exact(rec).skip(2).map(|s| {
            let g = |o| u16be(s, o).unwrap();
            Sprite { kind: s[0], ink: s[1] & 0x3F, lib: g(2), member: g(4), script: (g(6), g(8)), y: g(12) as i16, x: g(14) as i16, h: g(16), w: g(18), stretch: s[1] & 0x80 != 0, trails: s[1] & 0x40 != 0, color: (s[10], s[11]) }
        }).collect());
        p += n;
    }
    Some(Score { frames, special })
}

fn labels(d: &[u8]) -> Option<Vec<(u16, String)>> {
    let n = u16be(d, 0)? as usize;
    let text = d.get(2 + (n + 1) * 4..)?;
    let base = text.len() - (u16be(d, 2 + n * 4 + 2)? as usize).min(text.len());
    (0..n).map(|i| {
        let (f, a, b) = (u16be(d, 2 + i * 4)?, u16be(d, 4 + i * 4)? as usize, u16be(d, 8 + i * 4)? as usize);
        Some((f, text.get(base + a..base + b)?.iter().map(|&c| c as char).collect()))
    }).collect()
}
