//! Clicks every hotspot of every room and records what happens.
//!   crawl [room filter]
use resafe97::{lingo::value::{s, Value}, pano::PanoMovie, player::{assets::Files, platform::*, *}};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

fn run(p: &mut Player, v: &Shared, secs: f64) {
    let end = v.borrow().time + secs;
    while v.borrow().time < end && !p.quit { p.step() }
}

fn send(p: &mut Player, v: &Shared, e: &[Event]) {
    v.borrow_mut().script.extend(e.iter().cloned());
    while !v.borrow().script.is_empty() && !p.quit { p.step() }
}

fn start(tag: &str) -> (Player, Shared) {
    let v: Shared = Rc::new(RefCell::new(Virtual::new(std::env::temp_dir().join(format!("sc-{tag}.sav")))));
    let mut p = Player::new(Files::new("../extracted".as_ref()).unwrap(), Box::new(v.clone())).unwrap();
    v.borrow_mut().auto = true;
    run(&mut p, &v, 1.0);
    send(&mut p, &v, &[Event::Key { ch: '\u{1b}', code: 27, cmd: false, alt: false }, Event::Move(0, 0), Event::KeyUp(27)]);
    while p.probe("the frame").int() < 13 && !p.quit { p.step() }
    run(&mut p, &v, 0.5);
    send(&mut p, &v, &[Event::Move(100, 200), Event::Down, Event::Move(100, 200), Event::Up]);
    while p.frame_label() != Some("MAIN") && !p.quit { p.step() }
    (p, v)
}

fn main() {
    let filter = std::env::args().nth(1).unwrap_or_default().to_uppercase();
    let mut rooms: Vec<String> = std::fs::read_dir("../extracted/iso/MEDIA").unwrap().flatten().map(|f| f.file_name().to_string_lossy().to_uppercase())
        .filter(|n| n.len() == 3 && n.starts_with('R') && n.contains(&filter)).collect();
    // the longest ones first, so that none is left alone at the end
    rooms.sort_by_key(|r| std::cmp::Reverse(std::fs::metadata(format!("../extracted/iso/MEDIA/{r}/{r}.MOV")).map_or(0, |m| m.len())));
    let jobs = std::sync::Mutex::new(rooms.into_iter());
    let out = std::sync::Mutex::new(BTreeMap::new());
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get());
    std::thread::scope(|sc| for _ in 0..threads {
        sc.spawn(|| loop {
            let Some(r) = jobs.lock().unwrap().next() else { break };
            let t = std::panic::catch_unwind(|| room(&r)).unwrap_or_else(|_| "PANIC".into());
            out.lock().unwrap().insert(r, t);
        });
    });
    for (m, r) in out.into_inner().unwrap() { println!("== {m}\n{r}") }
}

fn room(r: &str) -> String {
    let Some(pano) = Files::new("../extracted".as_ref()).unwrap().find(&format!("D:\\MEDIA\\{r}\\{r}.MOV"), "").and_then(|f| PanoMovie::open(&f).ok()) else { return "no panorama\n".into() };
    let mut out = String::new();
    let mut seen = std::collections::BTreeSet::new();
    let (mut p, mut v) = start(r);
    for n in &pano.nodes {
        for h in &n.hotspots {
            if h.kind == "link" || h.kind == "undf" || !seen.insert(h.id) { continue }
            if p.quit || p.movie.name != "MAIN_ENG" || p.frame_label() != Some("MAIN") { (p, v) = start(r) }
            p.globals.insert("ggotoroomlist".into(), Value::list(vec![s(r), s(&n.id.to_string()), s("0"), s("0")]));
            p.command("SetupPanoMovie()");
            p.command("ShowPanoMovie()");
            run(&mut p, &v, 0.3);
            p.log.clear();
            let info = p.probe(&format!("getaProp(gHotSpotInfo, string({}))", h.id)).repr();
            let Some((x, y)) = p.face(h.id) else { continue };
            let t = std::time::Instant::now();
            send(&mut p, &v, &[Event::Move(x, y), Event::Down, Event::Move(x, y), Event::Move(x, y), Event::Up]);
            run(&mut p, &v, 6.0);
            let scene = p.probe("gSceneName").text();
            let end = format!("{} f{} {:?} {} node {:?}{}", p.movie.name, p.frame, p.frame_label().unwrap_or(""), scene, p.pano_state().map(|x| x.0), if v.borrow().stuck { " STUCK" } else { "" });
            out += &format!("  node {} hs {} {} {info}\n      -> {end} {:.2}s\n", n.id, h.id, h.kind, t.elapsed().as_secs_f64());
            for l in &p.log { out += &format!("      ! {l}\n") }
        }
    }
    out
}
