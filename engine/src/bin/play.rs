//! Plays without a window, following a script (commands in `player/driver.rs`).
//!   play <script>    AUTO=1 clicks when a script waits for too long; V=1 prints the trace
use resafe97::player::driver::Driver;

fn main() {
    let file = std::env::args().nth(1).expect("missing script file");
    let data = std::env::var("SC_DATA").unwrap_or("../extracted".into());
    let mut d = Driver::new(data.as_ref(), std::env::temp_dir().join("resafe97-test.sav")).unwrap();
    d.v.borrow_mut().auto = std::env::var("AUTO").is_ok();
    d.p.verbose = std::env::var("V").is_ok();
    let t0 = std::time::Instant::now();
    for line in std::fs::read_to_string(&file).unwrap().lines() {
        d.line(line.trim());
        for e in d.errors.drain(..) { println!("!! {e}") }
        println!("[{:7.2}s v{:7.1}] {line} -> {} f{} {:?} pano {:?}", t0.elapsed().as_secs_f64(), d.v.borrow().time, d.p.movie.name, d.p.frame, d.p.frame_label(), d.p.pano_state().map(|s| (s.0, s.1.pan)));
    }
    println!("warnings: {}", d.p.log.len());
    for l in &d.p.log { println!("  {l}") }
}
