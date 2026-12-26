//! QuickTime VR 1.0 panoramas (`STpn` track) and their cylindrical projection.
use crate::{cinepak::Cinepak, mov::*, smc::Smc};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct HotSpot {
    pub id: u16,
    /// In lower case: link, cnod, cmov, navg, anim, soun, stil, undf
    pub kind: String,
    /// Link ID in `pLnk` when kind == "link".
    pub link: u32,
    /// top, left, bottom, right; the X axis is mirrored with respect to the upright picture.
    pub rect: [u16; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pan: f32,
    pub tilt: f32,
    pub fov: f32,
}

#[derive(Clone, Debug)]
pub struct Link {
    pub id: u16,
    pub node: u32,
    pub view: View,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: u32,
    pub view: View,
    pub hotspots: Vec<HotSpot>,
    pub links: Vec<Link>,
}

pub struct PanoMovie {
    mov: Mov,
    pub nodes: Vec<Node>,
    scene: u32,
    hot: u32,
    pub w: usize,
    pub h: usize,
    tiles: usize,
    pub vpan: (f32, f32),
}

/// Picture of a node, already rotated to its natural orientation.
pub struct NodeImage {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u32>,
    pub hot: Vec<u8>,
}

fn fx(d: &[u8], o: usize) -> Option<f32> {
    Some(u32be(d, o)? as i32 as f32 / 65536.0)
}

fn node(sample: &[u8]) -> Option<Node> {
    let view = |d: &[u8], o| Some(View { pan: fx(d, o)?, tilt: fx(d, o + 4)?, fov: fx(d, o + 8)? });
    let mut n = Node { id: 0, view: View { pan: 0.0, tilt: 0.0, fov: 0.0 }, hotspots: vec![], links: vec![] };
    for (t, b, _) in atoms(sample) {
        match &t {
            b"pHdr" => {
                n.id = u32be(b, 0)?;
                n.view = view(b, 4)?;
            }
            b"pHot" => for i in 0..u16be(b, 2)? as usize {
                let e = b.get(4 + i * 56..60 + i * 56)?;
                n.hotspots.push(HotSpot {
                    id: u16be(e, 0)?,
                    kind: String::from_utf8_lossy(&e[4..8]).to_lowercase(),
                    link: u32be(e, 8)?,
                    rect: [u16be(e, 24)?, u16be(e, 26)?, u16be(e, 28)?, u16be(e, 30)?],
                });
            },
            b"pLnk" => for i in 0..u16be(b, 2)? as usize {
                let e = b.get(4 + i * 56..60 + i * 56)?;
                n.links.push(Link { id: u16be(e, 0)?, node: u32be(e, 12)?, view: view(e, 28)? });
            },
            _ => {}
        }
    }
    Some(n)
}

impl PanoMovie {
    pub fn open(path: &Path) -> Result<PanoMovie, String> {
        let mov = Mov::open(path)?;
        let t = mov.tracks.iter().find(|t| &t.handler == b"STpn").ok_or("not a QTVR 1.0 panorama")?;
        let bad = || "truncated panorama description".to_string();
        let g = |o| u32be(&t.desc, o).ok_or_else(bad);
        let (scene, hot) = (g(20)?, g(52)?);
        let vpan = (fx(&t.desc, 104).ok_or_else(bad)?, fx(&t.desc, 100).ok_or_else(bad)?);
        // The picture is stored rotated 90° counterclockwise.
        let (h, w, tiles) = (g(116)? as usize, g(120)? as usize, g(124)? as usize);
        if tiles == 0 || w % tiles != 0 {
            return Err(format!("unexpected tiling: {w}x{h}/{tiles}"));
        }
        let nodes = (0..t.samples.len())
            .map(|i| node(mov.sample(t, i)?).ok_or_else(|| format!("corrupt node {i}")))
            .collect::<Result<_, String>>()?;
        Ok(PanoMovie { nodes, scene, hot, w, h, tiles, vpan, mov })
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn load(&self, id: u32) -> Result<NodeImage, String> {
        let idx = self.nodes.iter().position(|n| n.id == id).ok_or_else(|| format!("missing node {id}"))?;
        let th = self.w / self.tiles;
        let (scene, hot) = (
            self.mov.track(self.scene).ok_or("missing scene track")?,
            self.mov.track(self.hot).ok_or("missing hotspot track")?,
        );
        if &scene.codec != b"cvid" || &hot.codec != b"smc " {
            return Err("unexpected panorama codec".into());
        }
        let mut img = NodeImage { w: self.w, h: self.h, rgb: vec![0; self.w * self.h], hot: vec![0; self.w * self.h] };
        let mut cv = Cinepak::new(self.h, th);
        let mut sm = Smc::new(self.h, th);
        for t in 0..self.tiles {
            cv.decode(self.mov.sample(scene, idx * self.tiles + t)?)?;
            sm.decode(self.mov.sample(hot, idx * self.tiles + t)?)?;
            for ry in 0..th {
                let x = self.w - 1 - (t * th + ry);
                for y in 0..self.h {
                    img.rgb[y * self.w + x] = cv.pixels[ry * self.h + y];
                    img.hot[y * self.w + x] = sm.pixels[ry * self.h + y];
                }
            }
        }
        Ok(img)
    }
}

impl View {
    /// Clamps to the limits of the panorama.
    pub fn clamp(mut self, vpan: (f32, f32)) -> View {
        self.pan = self.pan.rem_euclid(360.0);
        self.fov = self.fov.clamp(12.0, vpan.1 - vpan.0);
        let m = self.fov / 2.0;
        self.tilt = self.tilt.clamp(vpan.0 + m, vpan.1 - m);
        self
    }
}

/// Converts a window pixel to panorama coordinates (x, y).
pub struct Projector {
    f: f32,
    cx: f32,
    cy: f32,
    sin: f32,
    cos: f32,
    x0: f32,
    r: f32,
    h2: f32,
    w: f32,
}

impl Projector {
    pub fn new(v: View, w: usize, h: usize, img: &NodeImage) -> Projector {
        let t = v.tilt.to_radians();
        let r = img.w as f32 / std::f32::consts::TAU;
        Projector {
            f: h as f32 / 2.0 / (v.fov.to_radians() / 2.0).tan(),
            cx: w as f32 / 2.0,
            cy: h as f32 / 2.0,
            sin: t.sin(),
            cos: t.cos(),
            x0: pan_to_x(v.pan, img.w),
            r,
            h2: img.h as f32 / 2.0,
            w: img.w as f32,
        }
    }

    pub fn map(&self, px: f32, py: f32) -> (f32, f32) {
        let (dx, dy) = (px - self.cx, self.cy - py);
        let fwd = self.f * self.cos - dy * self.sin;
        let up = self.f * self.sin + dy * self.cos;
        let x = self.x0 + dx.atan2(fwd) * self.r;
        (x.rem_euclid(self.w), self.h2 - up / dx.hypot(fwd) * self.r)
    }
}

/// The QTVR angle grows counterclockwise (to the left).
/// The `pHot` rectangles use the coordinates of the rotated picture, so they
/// share that direction: x_upright = width - x_rect.
pub fn pan_to_x(pan: f32, w: usize) -> f32 {
    ((360.0 - pan) / 360.0 * w as f32).rem_euclid(w as f32)
}

pub fn render(img: &NodeImage, v: View, out: &mut [u32], stride: usize, w: usize, h: usize) {
    let p = &Projector::new(v, w, h, img);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let rows = h.div_ceil(threads);
    std::thread::scope(|s| for (t, band) in out.chunks_mut(rows * stride).take(threads).enumerate() {
        s.spawn(move || for y in t * rows..((t + 1) * rows).min(h) {
            for x in 0..w {
                let (sx, sy) = p.map(x as f32 + 0.5, y as f32 + 0.5);
                band[(y - t * rows) * stride + x] = bilinear(img, sx - 0.5, sy - 0.5);
            }
        });
    });
}

fn bilinear(img: &NodeImage, x: f32, y: f32) -> u32 {
    let x = x.rem_euclid(img.w as f32);
    let y = y.clamp(0.0, (img.h - 1) as f32);
    let (x0, y0) = (x as usize % img.w, y as usize);
    let (x1, y1) = ((x0 + 1) % img.w, (y0 + 1).min(img.h - 1));
    let (fx, fy) = ((x.fract() * 256.0) as u32, (y.fract() * 256.0) as u32);
    let px = |x, y| img.rgb[y * img.w + x];
    let (a, b, c, d) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
    let ch = |s: u32| {
        let g = |p: u32| p >> s & 255;
        let t = g(a) * (256 - fx) + g(b) * fx;
        let u = g(c) * (256 - fx) + g(d) * fx;
        ((t * (256 - fy) + u * fy) >> 16) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// ID of the hotspot under a window pixel (0 = none).
pub fn pick(img: &NodeImage, v: View, w: usize, h: usize, px: f32, py: f32) -> u8 {
    let (x, y) = Projector::new(v, w, h, img).map(px, py);
    if y < 0.0 || y >= img.h as f32 {
        return 0;
    }
    img.hot[y as usize * img.w + x as usize % img.w]
}
