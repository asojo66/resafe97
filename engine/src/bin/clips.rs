//! Decodes every movie in a folder; a second argument saves a contact sheet.
use resafe97::video::Clip;
use std::{path::PathBuf, sync::Mutex};

fn walk(d: PathBuf, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { walk(p, out) } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mov")) { out.push(p) }
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let mut files = vec![];
    walk(a.next().unwrap_or("../extracted/iso/MEDIA".into()).into(), &mut files);
    files.sort();
    let sheet = a.next();
    let filter = a.next().unwrap_or_default().to_uppercase();
    let (next, bad, thumbs) = (std::sync::atomic::AtomicUsize::new(0), Mutex::new(vec![]), Mutex::new(vec![]));
    std::thread::scope(|s| for _ in 0..8 { s.spawn(|| loop {
        let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
        let name = f.file_name().unwrap().to_string_lossy().to_uppercase();
        let run = || -> Result<Option<String>, String> {
            let c = Clip::open(f)?;
            let Some(mut r) = c.reel()? else { return Ok(Some(format!("{name}: sound only {:?}", c.sound.as_ref().map(|s| s.samples.len())))) };
            for k in 0..c.frames() {
                c.seek(&mut r, k)?;
                if k == c.frames() / 2 && (filter.is_empty() || filter.split(',').any(|x| name.contains(x))) {
                    thumbs.lock().unwrap().push((name.clone(), c.w, c.h, r.pixels().to_vec()));
                }
            }
            Ok(None)
        };
        match run() { Ok(None) => {} Ok(Some(m)) => println!("{m}"), Err(e) => bad.lock().unwrap().push(format!("{name}: {e}")) }
    }); });
    let bad = bad.into_inner().unwrap();
    println!("{} movies, {} with errors", files.len(), bad.len());
    bad.iter().for_each(|b| println!("  {b}"));
    if let Some(p) = sheet {
        let mut t = thumbs.into_inner().unwrap();
        t.sort();
        const W: usize = 1400;
        let (tw, th) = (140, 100);
        let rows = t.len().div_ceil(W / tw);
        let mut out = vec![0u8; W * rows * th * 3];
        for (i, (_, w, h, px)) in t.iter().enumerate() {
            let k = (*w as f32 / (tw - 4) as f32).max(*h as f32 / (th - 4) as f32);
            for y in 0..th { for x in 0..tw {
                let (sx, sy) = ((x as f32 * k) as usize, (y as f32 * k) as usize);
                if sx >= *w || sy >= *h { continue }
                let o = ((i / 10 * th + y) * W + i % 10 * tw + x) * 3;
                out[o..o + 3].copy_from_slice(&px[sy * w + sx].to_be_bytes()[1..]);
            } }
        }
        let mut e = png::Encoder::new(std::fs::File::create(p).unwrap(), W as u32, (rows * th) as u32);
        e.set_color(png::ColorType::Rgb);
        e.write_header().unwrap().write_image_data(&out).unwrap();
        println!("{}", t.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(" "));
    }
}
