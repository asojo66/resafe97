//! Sound. Almost every `.AIF` on the CD is really a WAV; only a few are true AIFF.
use crate::mov::u16be;
use std::path::Path;

pub struct Pcm {
    pub channels: u16,
    pub rate: u32,
    pub samples: Vec<f32>,
}

pub fn load(path: &Path) -> Result<Pcm, String> {
    let d = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&d).ok_or_else(|| format!("{}: unrecognised audio", path.display()))
}

fn parse(d: &[u8]) -> Option<Pcm> {
    let wav = d.get(..4)? == b"RIFF";
    if !wav && d.get(..4)? != b"FORM" {
        return None;
    }
    let (mut fmt, mut data, mut a, mut ima) = (None, None, 12usize, false);
    while let Some(h) = d.get(a..a + 8) {
        let raw: [u8; 4] = h[4..].try_into().ok()?;
        let n = if wav { u32::from_le_bytes(raw) } else { u32::from_be_bytes(raw) } as usize;
        let b = &d[a + 8..(a + 8 + n).min(d.len())];
        let le16 = |o: usize| Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?));
        match &h[..4] {
            b"fmt " => {
                if le16(0)? != 1 {
                    return None; // PCM only
                }
                fmt = Some((le16(2)?, u32::from_le_bytes(b.get(4..8)?.try_into().ok()?), le16(14)?));
            }
            b"data" => data = Some(b),
            b"COMM" => {
                // sample rate as an 80-bit float
                let e = (u16be(b, 8)? & 0x7FFF) as i32 - 16383;
                let m = u64::from_be_bytes(b.get(10..18)?.try_into().ok()?);
                fmt = Some((u16be(b, 0)?, (m as f64 * 2f64.powi(e - 63)) as u32, u16be(b, 6)?));
                if d.get(8..12)? == b"AIFC" {
                    ima = match b.get(18..22)? { b"NONE" => false, b"ima4" => true, _ => return None };
                }
            }
            b"SSND" => data = b.get(8..),
            _ => {}
        }
        a += 8 + n + (n & 1);
    }
    let (channels, rate, bits) = fmt?;
    let data = data?;
    if ima {
        return Some(Pcm { channels, rate, samples: crate::ima4::decode(data, channels as usize) });
    }
    let samples = match (bits, wav) {
        (8, true) => data.iter().map(|&s| (s as f32 - 128.0) / 128.0).collect(),
        (8, false) => data.iter().map(|&s| s as i8 as f32 / 128.0).collect(),
        (16, _) => data.chunks_exact(2).map(|c| {
            let c = [c[0], c[1]];
            (if wav { i16::from_le_bytes(c) } else { i16::from_be_bytes(c) }) as f32 / 32768.0
        }).collect(),
        _ => return None,
    };
    Some(Pcm { channels, rate, samples })
}

/// Mac `snd ` resource (formats 1 and 2, uncompressed 8 or 16-bit samples).
pub fn snd(d: &[u8]) -> Option<Pcm> {
    use crate::mov::u32be;
    let mut p = match u16be(d, 0)? { 1 => 4 + u16be(d, 2)? as usize * 6, 2 => 4, _ => return None };
    let n = u16be(d, p)? as usize;
    p += 2;
    let mut h = None;
    for i in 0..n {
        let c = u16be(d, p + i * 8)?;
        if c == 0x8051 || c == 0x8050 { h = Some(u32be(d, p + i * 8 + 4)? as usize) }
    }
    let h = h?;
    let rate = u32be(d, h + 8)? >> 16;
    match *d.get(h + 20)? {
        0 => {
            let len = u32be(d, h + 4)? as usize;
            let raw = d.get(h + 22..(h + 22 + len).min(d.len()))?;
            Some(Pcm { channels: 1, rate, samples: raw.iter().map(|&s| (s as f32 - 128.0) / 128.0).collect() })
        }
        0xFF => {
            let (ch, frames, bits) = (u32be(d, h + 4)?.max(1) as u16, u32be(d, h + 22)? as usize, u16be(d, h + 48)?);
            let raw = d.get(h + 64..(h + 64 + frames * ch as usize * bits as usize / 8).min(d.len()))?;
            let samples = if bits == 16 { raw.chunks_exact(2).map(|c| i16::from_be_bytes([c[0], c[1]]) as f32 / 32768.0).collect() } else { raw.iter().map(|&s| (s as f32 - 128.0) / 128.0).collect() };
            Some(Pcm { channels: ch, rate, samples })
        }
        _ => None,
    }
}

impl Pcm {
    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 / self.channels.max(1) as f64 / self.rate.max(1) as f64
    }
}
