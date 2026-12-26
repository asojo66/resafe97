//! Apple Graphics (`smc `) decoder, 8 bpp. Used by the hotspot track:
//! the index of each pixel is directly the hotspot ID.

pub struct Smc {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    c2: Vec<[u8; 2]>,
    c4: Vec<[u8; 4]>,
    c8: Vec<[u8; 8]>,
}

struct Rd<'a>(&'a [u8], usize);
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let r = self.0.get(self.1..self.1 + n).ok_or("smc: truncated frame")?;
        self.1 += n;
        Ok(r)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
}

impl Smc {
    pub fn new(width: usize, height: usize) -> Self {
        Smc { width, height, pixels: vec![0; width * height], c2: vec![[0; 2]; 256], c4: vec![[0; 4]; 256], c8: vec![[0; 8]; 256] }
    }

    fn block(&self, b: usize) -> [u8; 16] {
        let bw = self.width.div_ceil(4);
        let (x, y) = (b % bw * 4, b / bw * 4);
        std::array::from_fn(|k| {
            let (px, py) = (x + k % 4, y + k / 4);
            if px < self.width && py < self.height { self.pixels[py * self.width + px] } else { 0 }
        })
    }

    fn set(&mut self, b: usize, v: [u8; 16]) {
        let bw = self.width.div_ceil(4);
        let (x, y) = (b % bw * 4, b / bw * 4);
        for (k, c) in v.into_iter().enumerate() {
            let (px, py) = (x + k % 4, y + k / 4);
            if px < self.width && py < self.height {
                self.pixels[py * self.width + px] = c;
            }
        }
    }

    pub fn decode(&mut self, d: &[u8]) -> Result<(), String> {
        let total = self.width.div_ceil(4) * self.height.div_ceil(4);
        let mut r = Rd(d, 4);
        let (mut b, mut i2, mut i4, mut i8) = (0usize, 0usize, 0usize, 0usize);
        while b < total {
            let op = r.u8()?;
            let low = (op & 15) as usize + 1;
            let mut long = || -> Result<usize, String> { if op & 0x10 != 0 { Ok(r.u8()? as usize + 1) } else { Ok(low) } };
            match op >> 4 {
                0 | 1 => b += long()?,
                2 | 3 => {
                    let n = long()?;
                    let v = self.block(b.checked_sub(1).ok_or("smc: repeat without a previous block")?);
                    for _ in 0..n.min(total - b) { self.set(b, v); b += 1; }
                }
                4 | 5 => {
                    let n = long()? * 2;
                    let s = b.checked_sub(2).ok_or("smc: repeat without a previous pair")?;
                    let v = [self.block(s), self.block(s + 1)];
                    for k in 0..n.min(total - b) { self.set(b, v[k & 1]); b += 1; }
                }
                6 | 7 => {
                    let n = long()?;
                    let c = r.u8()?;
                    for _ in 0..n.min(total - b) { self.set(b, [c; 16]); b += 1; }
                }
                8 | 9 => {
                    let c = if op & 0x10 == 0 {
                        let c: [u8; 2] = r.take(2)?.try_into().unwrap();
                        self.c2[i2] = c; i2 = (i2 + 1) & 255; c
                    } else { self.c2[r.u8()? as usize] };
                    for _ in 0..low.min(total - b) {
                        let f = u16::from_be_bytes(r.take(2)?.try_into().unwrap());
                        self.set(b, std::array::from_fn(|k| c[(f >> (15 - k) & 1) as usize])); b += 1;
                    }
                }
                10 | 11 => {
                    let c = if op & 0x10 == 0 {
                        let c: [u8; 4] = r.take(4)?.try_into().unwrap();
                        self.c4[i4] = c; i4 = (i4 + 1) & 255; c
                    } else { self.c4[r.u8()? as usize] };
                    for _ in 0..low.min(total - b) {
                        let f = u32::from_be_bytes(r.take(4)?.try_into().unwrap());
                        self.set(b, std::array::from_fn(|k| c[(f >> (30 - 2 * k) & 3) as usize])); b += 1;
                    }
                }
                12 | 13 => {
                    let c = if op & 0x10 == 0 {
                        let c: [u8; 8] = r.take(8)?.try_into().unwrap();
                        self.c8[i8] = c; i8 = (i8 + 1) & 255; c
                    } else { self.c8[r.u8()? as usize] };
                    for _ in 0..low.min(total - b) {
                        let q = r.take(6)?;
                        let w = |i: usize| u32::from(q[i]) << 8 | u32::from(q[i + 1]);
                        let (v1, v2, v3) = (w(0), w(2), w(4));
                        let fa = (v1 & 0xFFF0) << 8 | v2 >> 4;
                        let fb = (v3 & 0xFFF0) << 8 | (v1 & 15) << 8 | (v2 & 15) << 4 | (v3 & 15);
                        self.set(b, std::array::from_fn(|k| {
                            let f = if k < 8 { fa } else { fb };
                            c[(f >> (21 - 3 * (k & 7)) & 7) as usize]
                        }));
                        b += 1;
                    }
                }
                14 => for _ in 0..low.min(total - b) {
                    let v: [u8; 16] = r.take(16)?.try_into().unwrap();
                    self.set(b, v); b += 1;
                },
                _ => return Err(format!("smc: unknown opcode {op:#x}")),
            }
        }
        Ok(())
    }
}
