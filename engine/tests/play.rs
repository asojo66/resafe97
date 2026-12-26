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

/// The view keeps the player's zoom when walking, changing rooms and leaving a puzzle.
#[test]
fn zoom_stays_when_moving() {
    let Some(mut d) = new_game("zoom") else { return };
    let fov = |d: &Driver| d.p.pano_state().unwrap().1.fov;
    assert_eq!(fov(&d), 56.0);
    // the link out of the phone box has a field of view of 0
    d.script("goto R00 5\ngoto R00 2");
    assert_eq!(fov(&d), 56.0);
    d.script("hold 16 0.5");
    let zoom = fov(&d);
    assert!((20.0..50.0).contains(&zoom), "{zoom}");
    d.script("goto R00 5\ngoto R00 1");
    assert_eq!(fov(&d), zoom);
    d.script("do setAt(gGoToRoomList, 1, \"R01\")\ndo setAt(gGoToRoomList, 2, \"6\")\ndo SetupPanoMovie()\ndo ShowPanoMovie()\nwait 1");
    assert_eq!((d.place(), fov(&d)), (("R01".into(), 6), zoom));
    d.script("at 6 click 300 170\nmovie R01 SWEEPER\nwait 6\ncast back\nwait 3");
    assert_eq!((d.p.movie.name.as_str(), fov(&d)), ("MAIN_ENG", zoom));
    assert!(d.errors.is_empty(), "{:?}", d.errors);
}

/// The game on the computer of room 1: the board is drawn by a single sprite with trails.
#[test]
fn minesweeper_can_be_won_and_lost() {
    let Some(mut d) = new_game("mines") else { return };
    d.script("at 6 click 300 170\nmovie R01 SWEEPER\nwait 6\ncast game\nwait 1");
    let tile = |row: i32, col: i32| (241 + (col - 1) * 16, 133 + (row - 1) * 16);
    let picture = |d: &Driver, (x, y): (i32, i32)| (-7..7).flat_map(|k| (-7..7).map(move |j| (x + j, y + k))).map(|(x, y)| d.p.fb[(y * 2 * 1280 + x * 2) as usize]).collect::<Vec<_>>();
    let blank = picture(&d, tile(1, 1));
    assert!((1..=10).all(|r| (1..=10).all(|c| picture(&d, tile(r, c)) == blank)), "the board is not complete");

    // the first tile is never a mine
    let (x, y) = tile(5, 5);
    d.line(&format!("click {x} {y}"));
    assert_ne!(picture(&d, (x, y)), blank);
    let mines = |d: &mut Driver| -> Vec<(i32, i32)> {
        (1..=10).map(|i| (d.p.probe(&format!("integer(item 1 of getAt(gMineList, {i}))")).int(), d.p.probe(&format!("integer(item 2 of getAt(gMineList, {i}))")).int())).collect()
    };
    let list = mines(&mut d);
    for (r, c) in &list { let (x, y) = tile(*r, *c); d.line(&format!("rclick {x} {y}")); assert_ne!(picture(&d, (x, y)), blank) }
    check(&mut d, "gLockOnMineCount = 10");
    check(&mut d, "gGameOver = 1");

    // another game, this time stepping on a mine
    let (x, y) = tile(5, 5);
    d.script(&format!("cast game\nwait 1\nclick {x} {y}"));
    check(&mut d, "gGameOver = 0");
    let (x, y) = { let (r, c) = mines(&mut d)[0]; tile(r, c) };
    d.line(&format!("click {x} {y}"));
    check(&mut d, "gGameOver = 1");
    d.script("cast back\nwait 3");
    assert_eq!(d.p.movie.name, "MAIN_ENG");
    assert!(d.errors.is_empty(), "{:?}", d.errors);
}

/// Panoramas are always corrected in full: the option is neither in the menu nor in the game.
#[test]
fn correction_option_is_gone() {
    let Some(mut d) = boot("option") else { return };
    let there = |d: &Driver| (1..d.p.ch.len()).filter_map(|c| d.p.member(d.p.ch[c].member)).any(|m| ["partial", "full"].iter().any(|n| m.name.to_lowercase().replace("hilite", "").replace("qtvr", "") == *n));
    assert!(!there(&d));
    d.line("move 230 270");
    d.line("wait 1");
    check(&mut d, "the name of member (the member of sprite 4) = \"infoEmpty\"");
    d.script("click 100 200\nuntil the frame >= 20\nwait 1");
    assert!(!there(&d));
}
