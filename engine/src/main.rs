#![windows_subsystem = "windows"]
//! ReSafe97: Safecracker (1997) on a modern PC. Window, sound and input for the player.
use minifb::{CursorStyle, Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamBuilder, Sink, Source};
use resafe97::{audio::Pcm, player::{assets::Files, platform::*, *}};
use std::{collections::HashMap, path::{Path, PathBuf}, rc::Rc, time::{Duration, Instant}};

struct Desktop {
    win: Window,
    start: Instant,
    /// Without a sound device the game runs silently.
    audio: Option<OutputStream>,
    sinks: HashMap<Voice, Sink>,
    saves: PathBuf,
    down: [bool; 2],
    /// Codes of the keys held down.
    keys: Vec<i32>,
    mouse: (i32, i32),
    dirty: bool,
    /// Last redraw: repeated now and then in case the window was covered or off screen.
    drawn: f64,
    cursor: u8,
    /// Wheel zoom: simulated key and when to release it.
    wheel: Option<(i32, f64)>,
    buf: Vec<u32>,
}

/// Character and code the game receives for each key.
fn translate(k: Key) -> Option<(char, i32)> {
    use Key::*;
    Some(match k {
        Escape => ('\u{1b}', 27),
        Space => (' ', 32),
        Enter | NumPadEnter => ('\r', 13),
        Backspace => ('\u{8}', 8),
        Tab => ('\t', 9),
        Left => ('\u{1c}', 37),
        Up => ('\u{1e}', 38),
        Right => ('\u{1d}', 39),
        Down => ('\u{1f}', 40),
        LeftShift | RightShift => ('\0', 16),
        LeftCtrl | RightCtrl => ('\0', 17),
        LeftAlt | RightAlt => ('\0', 18),
        _ => {
            let n = format!("{k:?}");
            let c = n.strip_prefix("Key").or(n.strip_prefix("NumPad")).unwrap_or(&n);
            if c.len() != 1 { return None }
            let c = c.chars().next()?;
            (c.to_ascii_lowercase(), c.to_ascii_uppercase() as i32)
        }
    })
}

/// Shows the executable's own icon (embedded by build.rs) in the title bar and the taskbar.
#[cfg(windows)]
fn set_icon(win: &Window) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn LoadImageW(module: *mut c_void, name: *const u16, kind: u32, w: i32, h: i32, flags: u32) -> *mut c_void;
        fn SendMessageW(win: *mut c_void, msg: u32, w: usize, l: isize) -> isize;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }
    const WM_SETICON: u32 = 0x80;
    const IMAGE_ICON: u32 = 1;
    // (ICON_SMALL, SM_CXSMICON) and (ICON_BIG, SM_CXICON)
    for (which, metric) in [(0, 49), (1, 11)] {
        // SAFETY: plain Win32 calls; resource 1 may be missing, and then the icon is null and is not used
        unsafe {
            let size = GetSystemMetrics(metric);
            let icon = LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as *const u16, IMAGE_ICON, size, size, 0);
            if !icon.is_null() { SendMessageW(win.get_window_handle(), WM_SETICON, which, icon as isize); }
        }
    }
}

/// Is a mouse button really down? The window misses the release if it happens outside it.
#[cfg(windows)]
fn pressed(button: usize) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    const SM_SWAPBUTTON: i32 = 23;
    // SAFETY: plain Win32 queries; keys 1 and 2 are the physical left and right buttons
    unsafe { GetAsyncKeyState(1 + (button as i32 ^ (GetSystemMetrics(SM_SWAPBUTTON) != 0) as i32)) < 0 }
}
#[cfg(not(windows))]
fn pressed(_: usize) -> bool { true }

impl Desktop {
    fn new(saves: PathBuf) -> Result<Desktop, String> {
        let win = Window::new("ReSafe97", WIN.0, WIN.1, WindowOptions { resize: true, scale_mode: minifb::ScaleMode::AspectRatioStretch, ..Default::default() }).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        set_icon(&win);
        let audio = OutputStreamBuilder::open_default_stream().ok().map(|mut s| { s.log_on_drop(false); s });
        Ok(Desktop { win, start: Instant::now(), audio, sinks: HashMap::new(), saves, down: [false; 2], keys: vec![], mouse: (-1, -1), dirty: true, drawn: 0.0, cursor: 0, wheel: None, buf: vec![0; WIN.0 * WIN.1] })
    }

    /// Mouse position in stage coordinates (the window can be resized).
    fn position(&self) -> (i32, i32) {
        let (w, h) = self.win.get_size();
        let k = (w as f32 / STAGE.0 as f32).min(h as f32 / STAGE.1 as f32).max(0.01);
        let (bx, by) = ((w as f32 - STAGE.0 as f32 * k) / 2.0, (h as f32 - STAGE.1 as f32 * k) / 2.0);
        self.win.get_unscaled_mouse_pos(MouseMode::Pass).map_or((-1, -1), |(x, y)| (((x - bx) / k).floor() as i32, ((y - by) / k).floor() as i32))
    }

    fn dialog(&self) -> rfd::FileDialog {
        let _ = std::fs::create_dir_all(&self.saves);
        rfd::FileDialog::new().set_directory(&self.saves).set_parent(&self.win)
    }
}

impl Platform for Desktop {
    fn now(&self) -> f64 { self.start.elapsed().as_secs_f64() }

    fn pump(&mut self, fb: &[u32], changed: bool, cursor: &Cursor) -> Vec<Event> {
        self.dirty |= changed || self.now() - self.drawn > 0.25;
        let (id, style) = match cursor {
            Cursor::Arrow => (1, CursorStyle::Arrow),
            Cursor::Hand => (2, CursorStyle::OpenHand),
            Cursor::Grab => (3, CursorStyle::ResizeAll),
            Cursor::Hidden => (4, CursorStyle::Arrow),
            Cursor::Custom(_) => (5, CursorStyle::Arrow),
        };
        if id != self.cursor {
            self.win.set_cursor_visibility(id < 4);
            self.win.set_cursor_style(style);
            self.cursor = id;
            self.dirty = true;
        }
        let mouse = self.position();
        let r = if let Cursor::Custom(img) = cursor {
            // the game's own cursors are drawn over the picture
            if self.dirty || mouse != self.mouse {
                self.buf.copy_from_slice(fb);
                let k = SCALE as i32;
                for i in 0..img.px.len() * SCALE * SCALE {
                    let (dx, dy) = ((i % (img.w * SCALE)) as i32, (i / (img.w * SCALE)) as i32);
                    let (x, y) = (mouse.0 * k + dx - img.w as i32 * k / 2, mouse.1 * k + dy - img.h as i32 * k / 2);
                    let c = img.px[(dy / k) as usize * img.w + (dx / k) as usize];
                    if c >> 24 != 0 && x >= 0 && y >= 0 && x < WIN.0 as i32 && y < WIN.1 as i32 { self.buf[y as usize * WIN.0 + x as usize] = c & 0xFFFFFF }
                }
                self.win.update_with_buffer(&self.buf, WIN.0, WIN.1)
            } else { self.win.update(); Ok(()) }
        } else if self.dirty { self.win.update_with_buffer(fb, WIN.0, WIN.1) } else { self.win.update(); Ok(()) };
        if self.dirty { self.drawn = self.now() }
        self.dirty = false;
        let mut ev = vec![];
        if r.is_err() || !self.win.is_open() { return vec![Event::Quit] }
        let mouse = self.position();
        if mouse != self.mouse { self.mouse = mouse; ev.push(Event::Move(mouse.0, mouse.1)) }
        let inside = self.win.get_unscaled_mouse_pos(MouseMode::Discard).is_some();
        for (i, b, d, u) in [(0, MouseButton::Left, Event::Down, Event::Up), (1, MouseButton::Right, Event::RightDown, Event::RightUp)] {
            let now = self.win.get_mouse_down(b) && (inside || pressed(i));
            if now != self.down[i] { self.down[i] = now; ev.push(if now { d } else { u }) }
        }
        let new = self.win.get_keys_pressed(KeyRepeat::No);
        let codes: Vec<(char, i32)> = new.iter().copied().filter_map(translate).collect();
        self.keys.extend(codes.iter().map(|k| k.1));
        let (cmd, alt) = (self.keys.contains(&17), self.keys.contains(&18));
        // the window library swallows Alt+F4
        if alt && new.contains(&Key::F4) { return vec![Event::Quit] }
        ev.extend(codes.into_iter().map(|(ch, code)| Event::Key { ch, code, cmd, alt }));
        let mut up: Vec<i32> = self.win.get_keys_released().into_iter().filter_map(translate).map(|k| k.1).collect();
        // nobody reports the release of a key after switching to another window (Alt+Tab).
        // On macOS the library answers the opposite of what it should, so it cannot be asked
        if !cfg!(target_os = "macos") && !self.win.is_active() { up.append(&mut self.keys) }
        self.keys.retain(|k| !up.contains(k));
        ev.extend(up.into_iter().map(Event::KeyUp));
        let now = self.now();
        if let Some((code, _)) = self.wheel.filter(|w| now > w.1) { self.wheel = None; ev.push(Event::KeyUp(code)) }
        if let Some((_, dy)) = self.win.get_scroll_wheel().filter(|w| w.1 != 0.0) {
            let code = if dy > 0.0 { 16 } else { 17 };
            if let Some((old, _)) = self.wheel.filter(|w| w.0 != code) { ev.push(Event::KeyUp(old)) }
            self.wheel = Some((code, now + 0.15));
            ev.push(Event::Key { ch: '\0', code, cmd: false, alt: false });
        }
        ev
    }

    fn wait(&mut self, secs: f64) { if secs > 0.0 { std::thread::sleep(Duration::from_secs_f64(secs)) } }
    fn spin(&mut self) { std::thread::sleep(Duration::from_micros(500)) }

    fn play(&mut self, v: Voice, pcm: &Rc<Pcm>, looped: bool, from: f64, vol: f32) {
        self.sinks.remove(&v);
        let Some(a) = &self.audio else { return };
        let sink = Sink::connect_new(a.mixer());
        sink.set_volume(vol);
        let skip = ((from * pcm.rate as f64) as usize * pcm.channels as usize).min(pcm.samples.len());
        let src = SamplesBuffer::new(pcm.channels, pcm.rate, &pcm.samples[skip..]);
        if looped { sink.append(src.repeat_infinite()) } else { sink.append(src) }
        self.sinks.insert(v, sink);
    }
    fn stop(&mut self, v: Voice) { self.sinks.remove(&v); }
    fn volume(&mut self, v: Voice, vol: f32) { if let Some(s) = self.sinks.get(&v) { s.set_volume(vol) } }

    fn save_path(&mut self, name: &str) -> Option<PathBuf> { self.dialog().set_file_name(name).save_file() }
    fn open_path(&mut self) -> Option<PathBuf> { self.dialog().pick_file() }
    fn alert(&mut self, msg: &str) { message(msg) }
    fn seed(&self) -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) }
}

fn message(m: &str) {
    rfd::MessageDialog::new().set_title("ReSafe97").set_description(m).show();
}

/// Looks for `extracted` next to the executable, in the current folder or in any parent.
fn data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::args().nth(1) { return Some(d.into()) }
    let from = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    from.iter().flatten().flat_map(|p| p.ancestors()).map(|p| p.join("extracted")).find(|p| p.join("iso/MEDIA").is_dir())
}

fn run() -> Result<(), String> {
    let data = data_dir().ok_or("Cannot find the \"extracted\" folder with the game data.\nThe README explains how to create it with tools/prepare.py.")?;
    let root = data.parent().unwrap_or(Path::new(".")).to_path_buf();
    let desk = Desktop::new(std::path::absolute(root.join("saves")).unwrap_or(root.join("saves")))?;
    let mut p = Player::new(Files::new(&data)?, Box::new(desk))?;
    while !p.quit { p.step() }
    if !p.log.is_empty() { let _ = std::fs::write(root.join("resafe97.log"), p.log.join("\n")); }
    Ok(())
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") { return println!("ReSafe97 {}", env!("CARGO_PKG_VERSION")) }
    if let Err(e) = run() {
        eprintln!("{e}");
        message(&e);
        std::process::exit(1)
    }
}
