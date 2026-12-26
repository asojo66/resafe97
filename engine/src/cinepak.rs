//! Cinepak (`cvid`) decoder: panoramas and most of the game's videos.

type Entry = [[u8; 3]; 4]; // 4 RGB pixels (2x2)

#[derive(Clone)]
struct Strip {
    v1: Box<[Entry; 256]>,
    v4: Box<[Entry; 256]>,
}

impl Default for Strip {
    fn default() -> Self {
        Strip { v1: Box::new([[[0; 3]; 4]; 256]), v4: Box::new([[[0; 3]; 4]; 256]) }
    }
}

pub struct Cinepak {
    pub width: usize,
    pub height: usize,
    /// 0x00RRGGBB
    pub pixels: Vec<u32>,
    strips: Vec<Strip>,
}

fn be16(d: &[u8], o: usize) -> Option<usize> {
    Some(((*d.get(o)? as usize) << 8) | *d.get(o + 1)? as usize)
}

fn load_codebook(book: &mut [Entry; 256], id: u8, data: &[u8]) {
    let mono = id & 0x04 != 0;
    let partial = id & 0x01 != 0;
    let n = if mono { 4 } else { 6 };
    let (mut pos, mut flags, mut mask) = (0usize, 0u32, 0u32);
    for e in book.iter_mut() {
        if partial {
            mask >>= 1;
            if mask == 0 {
                let Some(b) = data.get(pos..pos + 4) else { return };
                flags = u32::from_be_bytes(b.try_into().unwrap());
                pos += 4;
                mask = 0x8000_0000;
            }
            if flags & mask == 0 {
                continue;
            }
        }
        let Some(v) = data.get(pos..pos + n) else { return };
        pos += n;
        let (u, w) = if mono { (0, 0) } else { (v[4] as i8 as i32, v[5] as i8 as i32) };
        for k in 0..4 {
            let y = v[k] as i32;
            let c = |x: i32| x.clamp(0, 255) as u8;
            e[k] = [c(y + 2 * w), c(y - u / 2 - w), c(y + 2 * u)];
        }
    }
}

impl Cinepak {
    pub fn new(width: usize, height: usize) -> Self {
        Cinepak { width, height, pixels: vec![0; width * height], strips: vec![] }
    }

    fn put(&mut self, x: usize, y: usize, c: [u8; 3]) {
        if x < self.width && y < self.height {
            self.pixels[y * self.width + x] = u32::from_be_bytes([0, c[0], c[1], c[2]]);
        }
    }

    pub fn decode(&mut self, d: &[u8]) -> Result<(), String> {
        let err = || "cinepak: truncated frame".to_string();
        if d.len() < 10 {
            return Err(err());
        }
        let keep_books = d[0] & 1 == 0;
        let nstrips = be16(d, 8).ok_or_else(err)?;
        let (mut pos, mut y0) = (10usize, 0usize);
        for s in 0..nstrips {
            let size = be16(d, pos + 2).ok_or_else(err)?;
            let (top, left) = (be16(d, pos + 4).ok_or_else(err)?, be16(d, pos + 6).ok_or_else(err)?);
            let (bottom, right) = (be16(d, pos + 8).ok_or_else(err)?, be16(d, pos + 10).ok_or_else(err)?);
            // top==0 => coordinates relative to the previous strip
            let (ty, by) = if top == 0 { (y0, y0 + bottom) } else { (top, bottom) };
            let rect = (left, ty, right.min(self.width), by.min(self.height));
            if self.strips.len() <= s {
                self.strips.push(Strip::default());
            }
            if s > 0 && keep_books {
                self.strips[s] = self.strips[s - 1].clone();
            }
            let end = (pos + size).min(d.len());
            let mut p = pos + 12;
            while p + 4 <= end {
                let id = d[p];
                let csize = be16(d, p + 2).ok_or_else(err)?.max(4);
                let body = &d[p + 4..(p + csize).min(end)];
                match id {
                    0x20 | 0x21 | 0x24 | 0x25 => load_codebook(&mut self.strips[s].v4, id, body),
                    0x22 | 0x23 | 0x26 | 0x27 => load_codebook(&mut self.strips[s].v1, id, body),
                    0x30..=0x32 => self.vectors(s, id, body, rect),
                    _ => {}
                }
                p += csize;
            }
            pos += size.max(12);
            y0 = by;
        }
        Ok(())
    }

    fn vectors(&mut self, s: usize, id: u8, d: &[u8], (x0, y0, x1, y1): (usize, usize, usize, usize)) {
        let (mut pos, mut flags, mut mask) = (0usize, 0u32, 0u32);
        let mut bit = |pos: &mut usize| -> Option<bool> {
            mask >>= 1;
            if mask == 0 {
                flags = u32::from_be_bytes(d.get(*pos..*pos + 4)?.try_into().unwrap());
                *pos += 4;
                mask = 0x8000_0000;
            }
            Some(flags & mask != 0)
        };
        for y in (y0..y1).step_by(4) {
            for x in (x0..x1).step_by(4) {
                if id == 0x31 {
                    match bit(&mut pos) {
                        Some(true) => {}
                        Some(false) => continue,
                        None => return,
                    }
                }
                let v4 = if id == 0x32 {
                    false
                } else {
                    match bit(&mut pos) {
                        Some(b) => b,
                        None => return,
                    }
                };
                if v4 {
                    let Some(i) = d.get(pos..pos + 4) else { return };
                    pos += 4;
                    for q in 0..4 {
                        let e = self.strips[s].v4[i[q] as usize];
                        for k in 0..4 {
                            self.put(x + (q & 1) * 2 + (k & 1), y + (q >> 1) * 2 + (k >> 1), e[k]);
                        }
                    }
                } else {
                    let Some(&i) = d.get(pos) else { return };
                    pos += 1;
                    let e = self.strips[s].v1[i as usize];
                    for k in 0..16 {
                        self.put(x + (k & 3), y + (k >> 2), e[((k >> 3) << 1) | ((k & 3) >> 1)]);
                    }
                }
            }
        }
    }
}
