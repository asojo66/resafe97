//! Windowless tool: exports images and checks that the whole game can be decoded.
use resafe97::{audio, director::{load_palette, Dir}, pano::*, rooms};
use std::path::{Path, PathBuf};

fn png(path: &str, w: usize, h: usize, px: &[u32]) {
    let f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut e = png::Encoder::new(f, w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    let b: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    e.write_header().unwrap().write_image_data(&b).unwrap();
}

fn room(media: &Path, r: &str) -> PathBuf {
    media.join(r).join(format!("{r}.MOV"))
}

/// Decodes a whole room and cross-checks its hotspots with the Lingo table.
fn check_room(media: &Path, name: &str, all: &std::collections::BTreeMap<String, rooms::Room>) -> (usize, usize, Vec<String>) {
    let mut e = vec![];
    let p = match PanoMovie::open(&room(media, name)) { Ok(p) => p, Err(x) => return (0, 0, vec![format!("{name}: {x}")]) };
    let mut spots = 0;
    for n in &p.nodes {
        let img = match p.load(n.id) { Ok(i) => i, Err(x) => { e.push(format!("{name}/{}: {x}", n.id)); continue } };
        let mut seen = [false; 256];
        img.hot.iter().for_each(|&h| seen[h as usize] = true);
        for h in n.hotspots.iter().filter(|h| h.kind != "undf") {
            spots += 1;
            if !seen[h.id as usize & 255] { e.push(format!("{name}/{}: hotspot {} ({}) without pixels", n.id, h.id, h.kind)); }
            if h.kind == "link" {
                match n.links.iter().find(|l| l.id as u32 == h.link) {
                    Some(l) if p.node(l.node).is_some() => {}
                    _ => e.push(format!("{name}/{}: broken link {}", n.id, h.link)),
                }
            } else {
                match all[name].hotspots.get(&h.id.to_string()) {
                    None => e.push(format!("{name}/{}: {} {} without a Lingo entry", n.id, h.kind, h.id)),
                    Some(a) if h.kind == "cnod" => if let Some(t) = a.node { if p.node(t).is_none() { e.push(format!("{name}/{}: cnod {} -> missing node {t}", n.id, h.id)) } },
                    Some(a) if h.kind == "cmov" => {
                        let f = a.filename.clone().unwrap_or_default();
                        if !all.contains_key(&f) { e.push(format!("{name}/{}: cmov {} -> '{f}'", n.id, h.id)) }
                    }
                    _ => {}
                }
            }
        }
    }
    (p.nodes.len(), spots, e)
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage:\n  sctool check <extracted>\n  sctool pano <MEDIA> <R01> <node> <output.png> [hot]\n  sctool view <MEDIA> <R01> <node> <pan> <tilt> <fov> <output.png>\n  sctool cast <movie.dxr|cxt> <folder>\n  sctool score <movie.dxr>";
    let s: Vec<&str> = a.iter().map(|s| s.as_str()).collect();
    match s.as_slice() {
        ["check", data] => {
            let data = Path::new(data);
            let (media, all) = (data.join("iso/MEDIA"), rooms::load(data)?);
            let names: Vec<_> = all.keys().cloned().collect();
            let next = std::sync::atomic::AtomicUsize::new(0);
            let res = std::sync::Mutex::new(vec![]);
            std::thread::scope(|sc| for _ in 0..6 {
                sc.spawn(|| while let Some(n) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let r = check_room(&media, n, &all);
                    res.lock().unwrap().push(r);
                });
            });
            let r = res.into_inner().unwrap();
            let mut errs: Vec<_> = r.iter().flat_map(|x| x.2.clone()).collect();
            errs.sort();
            let (mut ok, mut stack) = (0, vec![media]);
            while let Some(d) = stack.pop() {
                for f in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten().map(|f| f.path()) {
                    let x = f.extension().map(|x| x.to_string_lossy().to_uppercase()).unwrap_or_default();
                    if f.is_dir() { stack.push(f) } else if x == "AIF" || x == "WAV" {
                        match audio::load(&f) { Ok(p) if !p.samples.is_empty() => ok += 1, Ok(_) => errs.push(format!("{}: empty", f.display())), Err(e) => errs.push(e) }
                    }
                }
            }
            println!("{} rooms, {} nodes, {} active hotspots, {ok} sounds", r.len(), r.iter().map(|x| x.0).sum::<usize>(), r.iter().map(|x| x.1).sum::<usize>());
            println!("{} issues", errs.len());
            errs.iter().for_each(|e| println!("  {e}"));
        }
        ["pano", media, r, n, out, rest @ ..] => {
            let img = PanoMovie::open(&room(Path::new(media), r))?.load(n.parse().map_err(|_| usage)?)?;
            let px: Vec<u32> = if rest.is_empty() { img.rgb } else {
                img.rgb.iter().zip(&img.hot).map(|(&p, &h)| if h == 0 { p >> 1 & 0x7F7F7F } else { (h as u32).wrapping_mul(0x9E3779B1) >> 8 }).collect()
            };
            png(out, img.w, img.h, &px);
        }
        ["view", media, r, n, pan, tilt, fov, out] => {
            let p = PanoMovie::open(&room(Path::new(media), r))?;
            let f = |s: &str| s.parse::<f32>().map_err(|_| usage.to_string());
            let v = View { pan: f(pan)?, tilt: f(tilt)?, fov: f(fov)? }.clamp(p.vpan);
            let img = p.load(n.parse().map_err(|_| usage)?)?;
            let mut o = vec![0; 920 * 560];
            render(&img, v, &mut o, 920, 920, 560);
            png(out, 920, 560, &o);
        }
        ["cast", file, out] => {
            // the movies live in <extracted>/movies
            if let Some(data) = Path::new(file).ancestors().nth(2) { load_palette(data)? }
            let d = Dir::open(Path::new(file))?;
            std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
            let (mut ok, mut bad) = (0, 0);
            for (l, lib) in d.libs.iter().enumerate() {
                for m in lib.members.iter().filter(|m| m.bitmap.is_some()) {
                    match d.bitmap(lib, m) {
                        Ok(b) if b.w > 0 && b.h > 0 => {
                            let name: String = m.name.chars().map(|c| if c.is_ascii_alphanumeric() || "-_. ".contains(c) { c } else { '_' }).collect();
                            png(&format!("{out}/{}_{:04}_{name}.png", l + 1, m.num), b.w, b.h, &b.px);
                            ok += 1;
                        }
                        Ok(_) => {}
                        Err(e) => { bad += 1; println!("{file} {}/{} {}: {e}", lib.name, m.num, m.name) }
                    }
                }
            }
            println!("{file}: {ok} bitmaps, {bad} errors");
        }
        ["score", file] => {
            let d = Dir::open(Path::new(file))?;
            d.libs.iter().enumerate().for_each(|(i, l)| println!("lib {} {} [{}] {} members", i + 1, l.name, l.path, l.members.len()));
            println!("labels {:?}", d.labels);
            for (f, fr) in d.score.frames.iter().enumerate() {
                println!("frame {}", f + 1);
                for (c, s) in fr.iter().enumerate().filter(|(_, s)| s.member != 0) {
                    let n = d.libs.get((s.lib as usize).wrapping_sub(1)).and_then(|l| l.members.iter().find(|m| m.num == s.member)).map(|m| m.name.as_str()).unwrap_or("?");
                    println!("  {:2} {}:{} {n:?} type={} ink={} pos=({},{}) {}x{} script={:?}", c + 1, s.lib, s.member, s.kind, s.ink, s.x, s.y, s.w, s.h, s.script);
                }
            }
        }
        _ => return Err(usage.into()),
    }
    Ok(())
}
