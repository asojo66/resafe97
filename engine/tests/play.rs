//! Real games without a window. Skipped if the game data has not been extracted.
use resafe97::player::driver::Driver;
use std::path::PathBuf;

fn boot(name: &str) -> Option<Driver> {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extracted");
    if !data.join("iso/MEDIA").is_dir() { eprintln!("data not extracted: test skipped"); return None }
    let save = std::env::temp_dir().join(format!("resafe97-{name}-{}.sav", std::process::id()));
    let mut d = Driver::new(&data, save).unwrap();
    d.v.borrow_mut().auto = true;
    d.script("wait 1\nesc\nuntil the frame >= 13\nwait 1");
    assert_eq!(d.p.movie.name, "MAIN_ENG");
    Some(d)
}

fn new_game(name: &str) -> Option<Driver> {
    let mut d = boot(name)?;
    d.script("click 100 200\nuntil the frame >= 20\nwait 1");
    assert_eq!(d.place(), ("R00".into(), 1));
    Some(d)
}

fn check(d: &mut Driver, expr: &str) {
    assert!(d.p.probe(expr).truth(), "{expr}: {:?} frame {} {:?}", d.p.movie.name, d.p.frame, d.p.log);
}

#[test]
fn intro_reaches_the_menu_and_starts_a_game() {
    let Some(mut d) = new_game("menu") else { return };
    check(&mut d, "gGameTime = \"19,30\"");
    check(&mut d, "count(gInventoryList) = 1");
}

/// Left alone, the intro ends in the menu.
#[test]
fn intro_plays_without_input() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extracted");
    if !data.join("iso/MEDIA").is_dir() { return }
    let mut d = Driver::new(&data, std::env::temp_dir().join("resafe97-intro.sav")).unwrap();
    d.script("wait 100");
    check(&mut d, "the frame >= 13");
}

/// Ctrl+S saves and Ctrl+P pauses until the next click.
#[test]
fn keyboard_shortcuts_work() {
    let Some(mut d) = new_game("ctrl") else { return };
    d.script("ctrl s\nwait 2");
    let file = d.v.borrow().save.clone();
    assert!(file.is_file(), "{} was not saved", file.display());
    let _ = std::fs::remove_file(file);
    d.v.borrow_mut().auto = false;
    let t = d.v.borrow().time;
    d.script("at 20 click 300 150\nctrl p\nwait 1");
    let paused = d.v.borrow().time - t;
    assert!((20.0..25.0).contains(&paused), "paused for {paused:.1} s");
}

#[test]
fn saving_and_restoring_keeps_the_game() {
    let Some(mut d) = new_game("save") else { return };
    d.script("do setAt(gGoToRoomList, 1, \"R01\")\ndo setAt(gGoToRoomList, 2, \"6\")\ndo SetupPanoMovie()\ndo ShowPanoMovie()\nwait 1\nclick 604 295\nwait 1\nclick 256 154\nwait 2");
    let file = d.v.borrow().save.clone();
    assert!(file.is_file(), "{} was not saved", file.display());
    let mut e = boot("save").unwrap();
    e.script("click 230 200\nuntil the frame >= 20\nwait 2");
    assert_eq!(e.p.pano_state().unwrap().0, 6);
    let _ = std::fs::remove_file(file);
}

/// Whoever is not in the house within ten minutes loses.
#[test]
fn time_runs_out() {
    let Some(mut d) = new_game("time") else { return };
    d.v.borrow_mut().auto = false;
    d.script("wait 540");
    check(&mut d, "the frame = 20");
    d.script("wait 30\nuntil the frame > 100");
    check(&mut d, "gGameTime = \"19,40\"");
    assert!(d.errors.is_empty(), "{:?}", d.errors);
}

/// SPOILER: the combination of the last safe opens the door and counts towards the percentage.
#[test]
fn final_code_opens_the_last_safe() {
    let Some(mut d) = new_game("final") else { return };
    d.script("movie R52 FINAL\nwait 3\nsp 2\nwait 6");
    for (i, n) in [5, 8, 4, 3, 7, 9, 0, 1, 2, 5, 6, 3].iter().enumerate() {
        for _ in 0..*n { d.line(&format!("sp {}", i + 3)) }
    }
    d.line("wait 1");
    check(&mut d, "findPos(gCrackedList, \"FINAL\") > 0");
    assert_eq!(d.p.movie.name, "MAIN_ENG");
}

/// Using the video tape plays the final scene and the credits, and quits the game.
#[test]
fn ending_plays_to_the_credits() {
    let Some(mut d) = new_game("ending") else { return };
    d.v.borrow_mut().auto = false;
    d.script("do addToObjectList(gInventoryObject, [#objName: 26, #fileName: \"VIDEOCAS.MOV\", #use: \"nothing\"])\nmovie R52 VIDEO\nwait 3\nclick 380 343\nwait 1\nat 160 click 300 150\nat 210 click 300 150\nclick 321 400\nmove 300 150\nwait 150\nwait 60");
    assert!(d.p.quit, "still in {} frame {}", d.p.movie.name, d.p.frame);
}
