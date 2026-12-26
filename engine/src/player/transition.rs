//! Director's stage transitions.
use super::{render::Rect, *};

#[derive(Clone, Copy)]
pub struct Transition {
    /// Director's number (1-52).
    pub kind: u8,
    /// The effect covers only what changes, instead of the whole stage.
    pub area: bool,
    pub secs: f64,
}

/// Longest wait for a transition.
const MAX: f64 = 1.0;

/// What a transition does to the pictures.
enum Effect {
    /// The new picture shows wherever the function returns less than the progress.
    Wipe(fn(f32, f32) -> f32),
    /// Slide towards a direction: (dx, dy, the new picture moves, the old one moves).
    Slide(i32, i32, bool, bool),
    Dissolve,
}

/// Directions of covers and reveals, in the order Director numbers them.
const COVER: [(i32, i32); 8] = [(0, 1), (-1, 1), (1, 1), (-1, 0), (1, 0), (0, -1), (-1, -1), (1, -1)];
const REVEAL: [(i32, i32); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

/// `x` and `y` go from 0 to 1 over the area.
fn effect(kind: u8) -> Effect {
    use Effect::*;
    // distance to the centre, from 0 to 1
    fn c(v: f32) -> f32 { (v * 2.0 - 1.0).abs() }
    match kind {
        1 => Wipe(|x, _| x),
        2 => Wipe(|x, _| 1.0 - x),
        3 => Wipe(|_, y| y),
        4 => Wipe(|_, y| 1.0 - y),
        5 => Wipe(|x, _| c(x)),
        6 => Wipe(|x, _| 1.0 - c(x)),
        7 => Wipe(|_, y| c(y)),
        8 => Wipe(|_, y| 1.0 - c(y)),
        9 => Wipe(|x, y| c(x).max(c(y))),
        10 => Wipe(|x, y| 1.0 - c(x).max(c(y))),
        11 => Slide(-1, 0, true, true),
        12 => Slide(1, 0, true, true),
        13 => Slide(0, 1, true, true),
        14 => Slide(0, -1, true, true),
        15..=22 => { let (x, y) = REVEAL[kind as usize - 15]; Slide(x, y, false, true) }
        29..=36 => { let (x, y) = COVER[kind as usize - 29]; Slide(x, y, true, false) }
        // the game's remaining ones are dissolves: smoother than the original's loose pixels
        _ => Dissolve,
    }
}

/// Mixes both pictures inside `r` at the moment `t` (0 to 1).
fn blend(kind: u8, t: f32, r: Rect, old: &[u32], new: &[u32], out: &mut [u32]) {
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    let at = |x: i32, y: i32| (r[1] + y) as usize * WIN.0 + (r[0] + x) as usize;
    let e = effect(kind);
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let i = at(x, y);
            out[i] = match e {
                Effect::Wipe(f) => if f((x as f32 + 0.5) / w as f32, v) < t { new[i] } else { old[i] },
                Effect::Slide(dx, dy, enters, leaves) => {
                    let (sx, sy) = ((w as f32 * t) as i32, (h as f32 * t) as i32);
                    // where each picture's pixel comes from
                    let n = if enters { (x + dx * (w - sx), y + dy * (h - sy)) } else { (x, y) };
                    let o = if leaves { (x - dx * sx, y - dy * sy) } else { (x, y) };
                    let inside = |(x, y): (i32, i32)| x >= 0 && y >= 0 && x < w && y < h;
                    if enters && inside(n) || !inside(o) { new[if inside(n) { at(n.0, n.1) } else { i }] } else { old[at(o.0, o.1)] }
                }
                Effect::Dissolve => if old[i] == new[i] { new[i] } else { mix(old[i], ((t * 255.0) as u32) << 24 | new[i] & 0xFFFFFF) },
            };
        }
    }
}

impl Player {
    /// Reads a transition member: `[0, chunk size, type, flags, duration in ms (2 bytes)]`.
    pub(super) fn transition_of(&self, id: MemberId) -> Option<Transition> {
        let s = self.member(id)?.spec.get(..6)?;
        Some(Transition { kind: s[2], area: s[3] & 1 == 0, secs: u16::from_be_bytes([s[4], s[5]]) as f64 / 1000.0 })
    }

    /// Goes from the picture `old` to the current one; `changed` is what differs.
    pub(super) fn play_transition(&mut self, tr: Transition, old: Vec<u32>, changed: Rect) {
        let (new, start) = (self.fb.clone(), self.plat.now());
        let r = if tr.area { changed } else { [0, 0, WIN.0 as i32, WIN.1 as i32] };
        let secs = tr.secs.min(MAX);
        self.fading = true;
        while !self.abort {
            let t = (self.plat.now() - start) / secs;
            if t >= 1.0 { break }
            blend(tr.kind, t as f32, r, &old, &new, &mut self.fb);
            self.changed = true;
            self.pump();
            self.plat.wait(0.004);
        }
        self.fading = false;
        self.fb = new;
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Colour (old, new or neither) at three heights and three widths of a full-stage transition.
    fn sample(kind: u8, t: f32) -> String {
        let n = WIN.0 * WIN.1;
        let mut out = vec![9; n];
        blend(kind, t, [0, 0, WIN.0 as i32, WIN.1 as i32], &vec![0; n], &vec![1; n], &mut out);
        [1, WIN.1 / 2, WIN.1 - 2].iter().flat_map(|y| [1, WIN.0 / 2, WIN.0 - 2].map(|x| char::from(b'0' + out[y * WIN.0 + x] as u8))).collect()
    }

    #[test]
    fn effects_advance_in_their_direction() {
        // the menu closes from the top and the bottom towards the middle, and then from the sides
        assert_eq!(sample(8, 0.4), "111000111");
        assert_eq!(sample(6, 0.4), "101101101");
        assert_eq!(sample(7, 0.4), "000111000");
        assert_eq!(sample(1, 0.4), "100100100");
        assert_eq!(sample(4, 0.4), "000000111");
        // push and cover upwards enter from below; reveal to the left uncovers the right
        assert_eq!(sample(14, 0.4), "000000111");
        assert_eq!(sample(33, 0.4), "100100100");
        assert_eq!(sample(21, 0.4), "001001001");
    }

    #[test]
    fn slides_move_the_picture() {
        let n = WIN.0 * WIN.1;
        let old: Vec<u32> = (0..n).map(|i| (i / WIN.0) as u32).collect();
        let new: Vec<u32> = old.iter().map(|y| y + 10_000).collect();
        let mut out = vec![0; n];
        blend(14, 0.25, [0, 0, WIN.0 as i32, WIN.1 as i32], &old, &new, &mut out);
        let (h, q) = (WIN.1, WIN.1 / 4);
        assert_eq!((out[0], out[(h - q - 1) * WIN.0], out[(h - q) * WIN.0], out[(h - 1) * WIN.0]), (q as u32, h as u32 - 1, 10_000, 10_000 + q as u32 - 1));
    }
}
