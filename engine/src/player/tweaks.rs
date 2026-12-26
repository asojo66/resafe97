//! Deliberate changes to the original game, all in one place.
//!
//! The original could draw panoramas with "partial" or "full" perspective correction, because the
//! latter was slow in 1997. The engine always draws them with full correction, so the option is
//! gone: its buttons never reach the stage and the pictures where they were painted are patched
//! when they are loaded, using nothing but the metal around them.
use super::assets::Image;

/// Buttons of the removed option: in the main menu and on the left of the game's frame.
pub fn removed(file: &str, member: &str) -> bool {
    file.to_ascii_uppercase().starts_with("MAIN_ENG") && ["partial", "partialHilite", "full", "fullHilite", "QTVRpartial", "QTVRfull"].iter().any(|n| n.eq_ignore_ascii_case(member))
}

/// Erases the drawings of the removed option from the backgrounds that contain them.
pub fn patch(file: &str, member: &str, img: &mut Image) {
    match (file.to_ascii_uppercase().as_str(), member, img.w, img.h) {
        // the menu, and the strip it shrinks to when it closes
        ("MAIN_ENG.DXR", "SC Main Menu.ph", 640, 480) => erase(img, [20, 231, 306, 291], 8),
        ("MAIN_ENG.DXR", "", 640, 10) => blend_columns(img, 40, 196),
        ("MAIN_ENG.CXT", "InterfaceLeft", 90, 282) => erase(img, [3, 194, 68, 261], 8),
        _ => {}
    }
}

type Rgb = [f32; 3];

fn rgb(p: u32) -> Rgb { [16, 8, 0].map(|s| (p >> s & 255) as f32) }

fn pack(c: Rgb) -> u32 { c.iter().fold(0xFF, |n, v| n << 8 | v.round().clamp(0.0, 255.0) as u32) }

/// Average colour of a rectangle, limited to the picture.
fn mean(img: &Image, x: std::ops::RangeInclusive<i32>, y: std::ops::Range<usize>) -> Rgb {
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for x in x.filter(|&x| x >= 0 && x < img.w as i32) {
        for y in y.clone() {
            let c = rgb(img.px[y * img.w + x as usize]);
            (0..3).for_each(|k| sum[k] += c[k]);
            n += 1.0;
        }
    }
    sum.map(|v| v / n)
}

/// Fills `[left, top, right, bottom]` with a gradient between the rows above and below, plus
/// the grain of the `n` nearest ones, which must be clean.
fn erase(img: &mut Image, [x0, y0, x1, y1]: [usize; 4], n: usize) {
    for x in x0..x1 {
        let near = x as i32 - 3..=x as i32 + 3;
        let (up, down) = (mean(img, near.clone(), y0 - 4..y0), mean(img, near.clone(), y1..y1 + 4));
        for y in y0..y1 {
            let t = (y - y0) as f32 / (y1 - y0) as f32;
            // the grain comes from the nearest strip, without its shading
            let row = if t < 0.5 { y0 - n + (y - y0) % n } else { y1 + n - 1 - (y1 - 1 - y) % n };
            let (grain, base) = (rgb(img.px[row * img.w + x]), mean(img, near.clone(), row..row + 1));
            img.px[y * img.w + x] = pack([0, 1, 2].map(|k| up[k] * (1.0 - t) + down[k] * t + grain[k] - base[k]));
        }
    }
}

/// Fills the columns `x0..x1` with a horizontal gradient between their neighbours.
fn blend_columns(img: &mut Image, x0: usize, x1: usize) {
    for y in 0..img.h {
        let at = |x: usize| rgb(img.px[y * img.w + x]);
        let (a, b) = (at(x0 - 1), at(x1));
        for x in x0..x1 {
            let t = (x - x0) as f32 / (x1 - x0) as f32;
            img.px[y * img.w + x] = pack([0, 1, 2].map(|k| a[k] * (1.0 - t) + b[k] * t));
        }
    }
}
