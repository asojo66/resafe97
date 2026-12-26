//! Blind test: opens each puzzle and clicks at random, collecting the interpreter's warnings.
//!   monkey [virtual seconds] [filter]
use resafe97::player::{assets::Files, platform::*, *};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

fn run(p: &mut Player, v: &Shared, secs: f64) {
    let end = v.borrow().time + secs;
    while v.borrow().time < end && !p.quit { p.step() }
}

fn send(p: &mut Player, v: &Shared, e: &[Event]) {
    v.borrow_mut().script.extend(e.iter().cloned());
    while !v.borrow().script.is_empty() && !p.quit { p.step() }
}

fn main() {
    let secs: f64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(120.0);
    let filter = std::env::args().nth(2).unwrap_or_default().to_uppercase();
    let mut movies: Vec<String> = std::fs::read_dir("../extracted/movies").unwrap().flatten().map(|f| f.file_name().to_string_lossy().to_uppercase())
        .filter(|n| n.starts_with('R') && n.contains(&filter)).map(|n| n.replace(".DXR", "")).collect();
    movies.sort();
    let jobs = std::sync::Mutex::new(movies.into_iter());
    let out = std::sync::Mutex::new(BTreeMap::new());
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get());
    std::thread::scope(|s| for _ in 0..threads {
        s.spawn(|| loop {
            let Some(m) = jobs.lock().unwrap().next() else { break };
            let r = std::panic::catch_unwind(|| one(&m, secs)).unwrap_or_else(|_| "PANIC".into());
            out.lock().unwrap().insert(m, r);
        });
    });
    for (m, r) in out.into_inner().unwrap() { println!("{m}: {r}") }
}

fn one(m: &str, secs: f64) -> String {
    let t0 = std::time::Instant::now();
    let v: Shared = Rc::new(RefCell::new(Virtual::new(std::env::temp_dir().join(format!("sc-{m}.sav")))));
    let mut p = Player::new(Files::new("../extracted".as_ref()).unwrap(), Box::new(v.clone())).unwrap();
    v.borrow_mut().auto = true;
    run(&mut p, &v, 1.0);
    send(&mut p, &v, &[Event::Key { ch: '\u{1b}', code: 27, cmd: false, alt: false }, Event::Move(0, 0), Event::KeyUp(27)]);
    let mut n = 0;
    while p.probe("the frame").int() < 13 && n < 100000 { p.step(); n += 1 }
    run(&mut p, &v, 0.5);
    send(&mut p, &v, &[Event::Move(100, 200), Event::Down, Event::Move(100, 200), Event::Up]);
    while p.frame_label() != Some("MAIN") && n < 100000 { p.step(); n += 1 }
    let (room, stem) = m.split_once('_').unwrap();
    p.globals.insert("gmovietoplay".into(), resafe97::lingo::value::s(&format!("D:\\MEDIA\\{room}\\{stem}.DXR")));
    p.command("go(label(\"PLAYMOVIE\"))");
    p.log.clear();
    run(&mut p, &v, 4.0);
    if p.movie.name != stem { return format!("does not open (still in {})  {:?}", p.movie.name, p.log) }
    let mut rng = 0x9E3779B97F4A7C15u64 ^ m.len() as u64;
    let mut r = |n: i32| { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; (rng % n.max(1) as u64) as i32 };
    let (start, mut clicks, mut seen) = (v.borrow().time, 0, std::collections::BTreeSet::new());
    // FWD: jumps straight to the "solved" state to visit the remaining frames
    let fwd = std::env::var("FWD").is_ok();
    let mut next = start;
    while v.borrow().time - start < secs && !p.quit && p.movie.name == stem {
        seen.insert(p.frame);
        if fwd && v.borrow().time > next && p.frame + 1 < p.frames() {
            next = v.borrow().time + 15.0;
            p.command("go(the frame + 1)");
            run(&mut p, &v, 1.0);
            continue;
        }
        let act: Vec<usize> = (1..p.ch.len()).filter(|&c| p.ch[c].visible && p.ch[c].member.1 != 0 && p.active(c) && p.rect(c)[0] > -500).collect();
        // the frame buttons (menu, exit) would end the test too soon
        let act: Vec<usize> = act.into_iter().filter(|c| r(12) == 0 || !(28..=30).contains(c)).collect();
        let (x, y) = if act.is_empty() || r(5) == 0 { (r(640), r(480)) } else {
            let q = p.rect(act[r(act.len() as i32) as usize]);
            (q[0] + 1 + r(q[2] - q[0] - 1), q[1] + 1 + r(q[3] - q[1] - 1))
        };
        let (x2, y2) = if r(3) == 0 { (r(640), r(480)) } else { (x, y) };
        send(&mut p, &v, &[Event::Move(x, y), Event::Down, Event::Move(x, y), Event::Move((x + x2) / 2, (y + y2) / 2), Event::Move(x2, y2), Event::Up]);
        run(&mut p, &v, 0.3);
        clicks += 1;
    }
    let stuck = v.borrow().stuck;
    format!("{clicks} clicks, frames {seen:?}, ended in {} {:?}{}{} {:.1}s\n{}", p.movie.name, p.frame_label(), if p.quit { " QUIT" } else { "" }, if stuck { " STUCK" } else { "" }, t0.elapsed().as_secs_f64(), p.log.iter().map(|l| format!("    {l}\n")).collect::<String>())
}
