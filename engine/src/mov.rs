//! Minimal QuickTime reader: tracks and sample tables.
use std::path::Path;

pub struct Track {
    pub id: u32,
    pub handler: [u8; 4],
    pub codec: [u8; 4],
    /// Whole `stsd` entry (including size and type).
    pub desc: Vec<u8>,
    /// (offset, size) of each sample within the file.
    pub samples: Vec<(usize, usize)>,
    /// (offset, number of samples) of each chunk.
    pub chunks: Vec<(usize, usize)>,
    /// Track time units per second.
    pub scale: u32,
    /// Start time of each sample (empty if they all last 1).
    pub times: Vec<u32>,
    /// Key samples (empty = all of them).
    pub sync: Vec<usize>,
    /// Edits: (duration in movie time, start in the track or -1 for a gap).
    pub edits: Vec<(u32, i32)>,
}

pub struct Mov {
    /// Movie time units per second, and duration.
    pub scale: u32,
    pub duration: u32,
    pub data: Vec<u8>,
    pub tracks: Vec<Track>,
}

pub fn u16be(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(o..o + 2)?.try_into().ok()?))
}
pub fn u32be(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

/// Iterates over atoms `(type, contents, offset_of_contents)`.
pub fn atoms(d: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8], usize)> {
    let mut a = 0usize;
    std::iter::from_fn(move || {
        let n = u32be(d, a)? as usize;
        let t: [u8; 4] = d.get(a + 4..a + 8)?.try_into().ok()?;
        let n = if n == 0 { d.len() - a } else { n };
        if n < 8 {
            return None;
        }
        let start = a + 8;
        let end = (a + n).min(d.len());
        a += n;
        Some((t, &d[start..end], start))
    })
}

fn child<'a>(d: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(d, |d, p| atoms(d).find(|(t, ..)| t == *p).map(|(_, b, _)| b))
}

impl Mov {
    pub fn open(path: &Path) -> Result<Mov, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let moov = child(&data, &[b"moov"]).ok_or("mov: missing moov")?;
        let tracks = atoms(moov).filter(|(t, ..)| t == b"trak").filter_map(|(_, b, _)| track(b)).collect();
        let h = child(moov, &[b"mvhd"]).ok_or("mov: missing mvhd")?;
        let (scale, duration) = (u32be(h, 12).unwrap_or(600).max(1), u32be(h, 16).unwrap_or(0));
        Ok(Mov { scale, duration, tracks, data })
    }

    pub fn track(&self, id: u32) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn sample(&self, t: &Track, i: usize) -> Result<&[u8], String> {
        let &(o, n) = t.samples.get(i).ok_or_else(|| format!("mov: missing sample {i}"))?;
        self.data.get(o..o + n).ok_or_else(|| "mov: sample outside the file".into())
    }
}

fn track(d: &[u8]) -> Option<Track> {
    let id = u32be(child(d, &[b"tkhd"])?, 12)?;
    let handler = child(d, &[b"mdia", b"hdlr"])?.get(8..12)?.try_into().ok()?;
    let st = child(d, &[b"mdia", b"minf", b"stbl"])?;
    let desc = child(st, &[b"stsd"])?.get(8..)?.to_vec();
    let codec = desc.get(4..8)?.try_into().ok()?;

    let (sz, co, sc) = (child(st, &[b"stsz"])?, child(st, &[b"stco"])?, child(st, &[b"stsc"])?);
    let (fixed, n) = (u32be(sz, 4)? as usize, u32be(sz, 8)? as usize);
    let runs: Vec<(usize, usize)> = (0..u32be(sc, 4)? as usize)
        .map_while(|i| Some((u32be(sc, 8 + i * 12)? as usize, u32be(sc, 12 + i * 12)? as usize)))
        .collect();
    let (mut samples, mut chunks) = (Vec::new(), Vec::new());
    // in audio every sample lasts 1 and takes a few bytes: the chunks are enough
    let audio = &handler == b"soun";
    for c in 0..u32be(co, 4)? as usize {
        let mut off = u32be(co, 8 + c * 4)? as usize;
        let per = runs.iter().rev().find(|r| r.0 <= c + 1)?.1;
        chunks.push((off, per));
        if audio { continue }
        for _ in 0..per {
            let i = samples.len();
            if i >= n {
                break;
            }
            let size = if fixed != 0 { fixed } else { u32be(sz, 12 + i * 4)? as usize };
            samples.push((off, size));
            off += size;
        }
    }
    let scale = u32be(child(d, &[b"mdia", b"mdhd"])?, 12)?.max(1);
    let st_ts = child(st, &[b"stts"])?;
    let mut times = vec![];
    if u32be(st_ts, 12) != Some(1) {
        let mut now = 0u32;
        for i in 0..u32be(st_ts, 4)? as usize {
            let (n, dur) = (u32be(st_ts, 8 + i * 8)?, u32be(st_ts, 12 + i * 8)?);
            for _ in 0..n { times.push(now); now += dur }
        }
    }
    let sync = child(st, &[b"stss"]).map_or(vec![], |b| (0..b.len() / 4 - 2).filter_map(|i| Some(u32be(b, 8 + i * 4)? as usize - 1)).collect());
    let edits = child(d, &[b"edts", b"elst"]).map_or(vec![], |b| (0..u32be(b, 4).unwrap_or(0) as usize)
        .filter_map(|i| Some((u32be(b, 8 + i * 12)?, u32be(b, 12 + i * 12)? as i32))).collect());
    Some(Track { id, handler, codec, desc, samples, chunks, scale, times, sync, edits })
}
