//! Built-in functions of Director and of the Xtras the game uses.
use super::{interp::Frame, transition::Transition, *};
use std::cmp::Ordering;

pub const XTRAS: [&str; 4] = ["fileio", "QTVRXtra", "DirectSound", "timextra"];

fn insert_sorted<T>(v: &mut Vec<T>, x: T, key: impl Fn(&T) -> &Value) {
    let i = v.iter().position(|y| key(y).order(key(&x)) == Ordering::Greater).unwrap_or(v.len());
    v.insert(i, x);
}

impl Player {
    pub(super) fn builtin(&mut self, name: &str, a: Vec<Value>, f: &mut Frame) -> Value {
        let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Void);
        let int = |i: usize| a.get(i).map_or(0, |v| v.int());
        let text = |i: usize| a.get(i).map_or(String::new(), |v| v.text());
        if name.starts_with("qtvr") || name == "isqtvrmovie" { return self.qtvr_call(name, &a) }
        match name {
            // values
            "voidp" => b(arg(0).is_void()),
            "objectp" => b(matches!(arg(0), Value::Object(_) | Value::Instance(_) | Value::List(_) | Value::Props(_) | Value::Xtra(_))),
            "integerp" => b(matches!(arg(0), Value::Int(_))),
            "stringp" => b(matches!(arg(0), Value::Str(_))),
            "floatp" => b(matches!(arg(0), Value::Float(_))),
            "symbolp" => b(matches!(arg(0), Value::Sym(_))),
            "listp" => b(matches!(arg(0), Value::List(_) | Value::Props(_))),
            "string" => s(&text(0)),
            "integer" => match arg(0) { Value::Void => Value::Void, v => v.num().map_or(Value::Void, |f| Value::Int(f.round() as i32)) },
            "float" => Value::Float(arg(0).float()),
            "value" => match arg(0) { Value::Str(t) => self.value_of(&t, f), v => v },
            "do" => { self.do_text(&text(0), f); Value::Void }
            "abs" => match arg(0) { Value::Float(x) => Value::Float(x.abs()), v => Value::Int(v.int().abs()) },
            "power" => Value::Float(arg(0).float().powf(arg(1).float())),
            "sqrt" => Value::Float(arg(0).float().sqrt()),
            "random" => {
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                Value::Int((self.rng % int(0).max(1) as u64) as i32 + 1)
            }
            // texts
            "length" => Value::Int(text(0).chars().count() as i32),
            "numtochar" => s(&char::from_u32(int(0) as u32).unwrap_or(' ').to_string()),
            "chartonum" => Value::Int(text(0).chars().next().map_or(0, |c| c as i32)),
            "offset" => {
                let low = |t: String| t.chars().map(|c| c.to_ascii_lowercase()).collect::<Vec<_>>();
                let (n, h) = (low(text(0)), low(text(1)));
                Value::Int(if n.is_empty() { 0 } else { h.windows(n.len()).position(|w| w == n).map_or(0, |i| i as i32 + 1) })
            }
            // geometry
            "rect" => Value::Rect([int(0), int(1), int(2), int(3)]),
            "point" => Value::Point([int(0), int(1)]),
            "intersect" => match (arg(0), arg(1)) {
                (Value::Rect(p), Value::Rect(q)) => {
                    let r = [p[0].max(q[0]), p[1].max(q[1]), p[2].min(q[2]), p[3].min(q[3])];
                    Value::Rect(if r[0] < r[2] && r[1] < r[3] { r } else { [0; 4] })
                }
                _ => Value::Rect([0; 4]),
            },
            "inside" => match (arg(0), arg(1)) { (Value::Point(p), Value::Rect(r)) => b(p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3]), _ => b(false) },
            // lists
            "list" => Value::list(a),
            "count" | "getat" | "setat" | "add" | "append" | "addat" | "addprop" | "deleteat" | "deleteprop" | "findpos" | "findposnear" | "getaprop" | "getprop" | "getpos" | "getpropat" | "setaprop" | "sort" | "getlast" => {
                match list_call(name, &a) { Ok(v) => v, Err(e) => { self.note(format!("{name}({}): {e}", a.iter().map(|v| v.repr()).collect::<Vec<_>>().join(", "))); Value::Void } }
            }
            // playback
            "go" => { self.go(&arg(0), a.get(1)); Value::Void }
            "play" => {
                match a.len() {
                    0 => match self.play_stack.pop() {
                        Some((m, f)) => self.pending = Some(Pending { movie: m, frame: Value::Int(f as i32) }),
                        None => self.note("play done without a previous movie".into()),
                    },
                    1 => self.go(&arg(0), None),
                    _ => {
                        self.play_stack.push((self.movie.name.clone(), self.frame + 1));
                        self.pending = Some(Pending { movie: text(1), frame: arg(0) });
                    }
                }
                Value::Void
            }
            "label" => Value::Int(self.label(&text(0)).unwrap_or(0) as i32),
            "pause" => { self.paused = true; Value::Void }
            "continue" => { if std::mem::take(&mut self.paused) { self.resume = true } Value::Void }
            "updatestage" => { self.update_stage(); Value::Void }
            "nothing" => { self.soft_pump(); Value::Void }
            "delay" => { let end = self.plat.now() + int(0) as f64 / 60.0; self.wait_until(end); Value::Void }
            "quit" | "halt" | "shutdown" | "restart" => { self.stop_all(); Value::Void }
            "dontpassevent" => { self.dont_pass = true; Value::Void }
            "pass" => { self.passed = true; Value::Void }
            "clearglobals" => { self.globals.clear(); Value::Void }
            "starttimer" => { self.timer = self.plat.now(); Value::Void }
            "cursor" => { self.cursor = self.cursor_value(&arg(0)).unwrap_or_default(); Value::Void }
            "rollover" => {
                if a.is_empty() { return Value::Int(self.sprite_at(self.input.mouse.0, self.input.mouse.1) as i32) }
                let c = int(0).clamp(0, CHANNELS as i32) as usize;
                if let Some(g) = self.grab { return b(g == c) }
                let (r, (x, y)) = (self.rect(c), self.input.mouse);
                b(self.ch[c].member.1 != 0 && self.ch[c].visible && x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
            }
            "puppetsprite" => { let c = int(0); if (1..=CHANNELS as i32).contains(&c) { self.ch[c as usize].puppet = arg(1).truth() } Value::Void }
            "puppettransition" => {
                self.transition = match arg(0) {
                    Value::Member(id) => self.transition_of(id),
                    // number, quarters of a second, step size, only what changes
                    _ => Some(Transition { kind: int(0) as u8, area: a.len() < 4 || arg(3).truth(), secs: if a.len() > 1 { arg(1).float() / 4.0 } else { 0.5 } }),
                };
                Value::Void
            }
            // sound
            "puppetsound" => {
                let (chan, v) = if a.len() > 1 { (int(0).max(1) as usize, arg(1)) } else { (1, arg(0)) };
                if !matches!(v, Value::Str(_)) && v.int() <= 0 { self.stop_sound(chan); return Value::Void }
                let id = self.find_member(&v, None);
                if id.1 == 0 { self.note(format!("missing sound: {}", v.repr())) } else { self.puppet_sound(chan, id) }
                Value::Void
            }
            "soundbusy" => { self.soft_pump(); b(self.busy(int(0) as usize)) }
            "sound stop" | "sound close" => { self.stop_sound(int(0) as usize); Value::Void }
            "sound playfile" => {
                match self.pcm_file(&text(1)) { Some(p) => self.start_sound(int(0) as usize, p, false, 0.0), None => self.note(format!("cannot find sound {}", text(1))) }
                Value::Void
            }
            "sound fadeout" => { self.fades.push((int(0) as usize, self.plat.now(), (int(1).max(1)) as f64 / 60.0)); Value::Void }
            "dsopen" => Value::Int(1),
            "dsclose" => { for i in 0..self.ds.len() { self.stop_sound(100 + i); self.ds[i].0 = None } Value::Void }
            "dsnewsound" => {
                let Some(p) = self.pcm_file(&text(0)) else { self.note(format!("cannot find sound {}", text(0))); return Value::Int(0) };
                let i = self.ds.iter().position(|d| d.0.is_none()).unwrap_or(self.ds.len());
                if i == self.ds.len() { self.ds.push((None, 0)) }
                self.ds[i] = (Some(p), 0);
                Value::Int(i as i32 + 1)
            }
            "dsplay" | "dssetloop" | "dsdelsound" | "dssetvolume" | "dsgetvolume" | "dsisplaying" => {
                if name == "dsisplaying" { self.soft_pump() }
                let i = (int(0) - 1) as usize;
                let Some((Some(p), vol)) = self.ds.get(i).cloned() else { return Value::Int(0) };
                match name {
                    "dsplay" => self.start_sound(100 + i, p, false, 0.0),
                    "dssetloop" => { let l = arg(1).truth(); self.start_sound(100 + i, p, l, 0.0) }
                    "dsdelsound" => { self.stop_sound(100 + i); self.ds[i].0 = None }
                    "dssetvolume" => { self.ds[i].1 = int(1); let g = self.gain(100 + i); self.plat.volume(100 + i, g) }
                    "dsgetvolume" => return Value::Int(vol),
                    _ => return b(self.busy(100 + i)),
                }
                Value::Int(1)
            }
            // text fields
            "lineheight" => { let id = self.find_member(&arg(0), None); Value::Int(self.text_of(id).line) }
            "linepostolocv" => { let id = self.find_member(&arg(0), None); Value::Int((int(1) - 1) * self.text_of(id).line) }
            "scrollbyline" => {
                let id = self.find_member(&arg(0), None);
                let v = self.scroll_top(id) + int(1) * self.text_of(id).line;
                self.set_scroll(id, v);
                let end = self.plat.now() + 0.06;
                self.wait_until(end);
                Value::Void
            }
            // Xtras
            "xtra" => match arg(0) { Value::Int(n) => XTRAS.get((n - 1) as usize).map_or(Value::Void, |x| Value::Xtra((*x).into())), v => Value::Xtra(v.text().into()) },
            "new" => match arg(0) {
                Value::Xtra(n) => {
                    self.instances.push(if n.eq_ignore_ascii_case("fileio") { Instance::File(FileIo::default()) } else { Instance::Qtvr(Default::default()) });
                    Value::Instance(self.instances.len() - 1)
                }
                v => { self.note(format!("new of {}", v.repr())); Value::Void }
            },
            "gettime" => Value::Int(self.plat.now() as i32 + 1000),
            "bgonekey" => { self.plat.wait(0.025); self.soft_pump(); b(self.input.keys.contains(&int(0))) }
            "openfile" | "status" | "closefile" | "readline" | "readchar" | "readfile" | "writestring" | "writechar" | "createfile" | "displaysave" | "displayopen" | "error" | "setfinderinfo" => self.file_call(name, &a),
            "alert" => { let m = text(0); self.note(format!("alert: {m}")); self.plat.alert(&m); Value::Void }
            "print" => { let id = self.find_member(&arg(0), None); self.print(id); Value::Void }
            "beep" | "preload" | "preloadcast" | "preloadmember" | "preloadmovie" | "unload" | "unloadcast" | "unloadmember" | "unloadmovie" | "forget" | "movetofront" | "puppettempo" | "restorepuppetstate" => Value::Void,
            _ => { self.note(format!("unknown handler: {name}({})", a.iter().map(|v| v.repr()).collect::<Vec<_>>().join(", "))); Value::Void }
        }
    }

    pub(super) fn wait_until(&mut self, t: f64) {
        while self.plat.now() < t && !self.abort { self.soft_pump() }
    }

    /// Saves a member's picture as a BMP (the original sent it to the printer).
    fn print(&mut self, id: MemberId) {
        let Some(img) = self.lib(id.0).and_then(|l| l.file.image(l.index, id.1, Cut::Opaque)) else { return };
        let Some(p) = self.plat.save_path("Certificate.bmp") else { return };
        let size = 54 + img.w * img.h * 4;
        let mut d = b"BM".to_vec();
        for n in [size as u32, 0, 54, 40, img.w as u32, (img.h as i32).wrapping_neg() as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { d.extend(n.to_le_bytes()) }
        for px in &img.px { d.extend(px.to_le_bytes()) }
        if let Err(e) = std::fs::write(&p, d) { self.note(format!("{}: {e}", p.display())) }
    }

    fn file_call(&mut self, name: &str, a: &[Value]) -> Value {
        let text = |i: usize| a.get(i).map_or(String::new(), |v| v.text());
        match name {
            "displaysave" => return self.plat.save_path(&text(2)).map_or(Value::Void, |p| s(&p.to_string_lossy())),
            "displayopen" => return self.plat.open_path().map_or(Value::Void, |p| s(&p.to_string_lossy())),
            "error" => return s("File error"),
            _ => {}
        }
        // only drive D: holds the CD
        let path = text(1);
        let real = if name == "openfile" && path.get(1..9).is_some_and(|p| p.eq_ignore_ascii_case(":\\media\\")) {
            if path.starts_with(['D', 'd']) { self.files.find(&path, "") } else { None }
        } else if path.is_empty() { None } else { Some(PathBuf::from(&path)) };
        let Some(Value::Instance(i)) = a.first() else { return Value::Void };
        let Some(Instance::File(f)) = self.instances.get_mut(*i) else { return Value::Void };
        const MISSING: i32 = -37;
        match name {
            "status" => return Value::Int(f.status),
            "createfile" => f.status = real.map_or(MISSING, |p| if std::fs::write(p, "").is_ok() { 0 } else { MISSING }),
            "openfile" => {
                *f = FileIo { status: MISSING, write: a.get(2).is_some_and(|v| v.int() == 2), ..Default::default() };
                if let Some(d) = real.as_ref().and_then(|p| std::fs::read(p).ok()) { *f = FileIo { path: real, data: d, status: 0, ..std::mem::take(f) } }
            }
            "closefile" => if let (true, Some(p)) = (f.write, f.path.take()) { if std::fs::write(p, &f.data).is_err() { f.status = MISSING } },
            "writestring" | "writechar" => f.data.extend(text(1).chars().map(|c| if c as u32 > 255 { b'?' } else { c as u8 })),
            "readline" | "readchar" | "readfile" => {
                if f.path.is_none() || f.pos >= f.data.len() { return if name == "readfile" { Value::Void } else { s(if name == "readchar" { "\r" } else { "" }) } }
                let rest = &f.data[f.pos..];
                let n = match name { "readchar" => 1, "readfile" => rest.len(), _ => rest.iter().position(|&c| c == 13).map_or(rest.len(), |i| i + 1) };
                let r: String = rest[..n].iter().map(|&c| c as char).collect();
                f.pos += n;
                return s(&r);
            }
            _ => {}
        }
        Value::Void
    }
}

fn list_call(name: &str, a: &[Value]) -> Result<Value, &'static str> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Void);
    let idx = |i: usize| (arg(i).int() - 1) as usize;
    Ok(match a.first() {
        Some(Value::List(l)) => {
            let mut v = l.v.borrow_mut();
            match name {
                "count" => Value::Int(v.len() as i32),
                "getat" | "getprop" | "getaprop" => v.get(idx(1)).cloned().ok_or("index out of range")?,
                "getlast" => v.last().cloned().unwrap_or(Value::Void),
                "setat" | "setaprop" => {
                    let i = idx(1);
                    if i > 1 << 16 { return Err("index out of range") }
                    if i >= v.len() { v.resize_with(i + 1, || Value::Int(0)) }
                    v[i] = arg(2);
                    Value::Void
                }
                "add" if l.sorted.get() => { insert_sorted(&mut v, arg(1), |x| x); Value::Void }
                "add" | "append" => { v.push(arg(1)); Value::Void }
                "addat" => { let i = idx(1).min(v.len()); v.insert(i, arg(2)); Value::Void }
                "deleteat" => { if idx(1) >= v.len() { return Err("index out of range") } v.remove(idx(1)); Value::Void }
                "getpos" | "findpos" => { let x = arg(1); Value::Int(v.iter().position(|y| y.eq(&x)).map_or(0, |i| i as i32 + 1)) }
                "findposnear" => { let x = arg(1); Value::Int(v.iter().position(|y| y.order(&x) != Ordering::Less).unwrap_or(v.len()) as i32 + 1) }
                "sort" => { v.sort_by(|x, y| x.order(y)); l.sorted.set(true); Value::Void }
                _ => return Err("not a property list"),
            }
        }
        Some(Value::Props(l)) => {
            let mut v = l.v.borrow_mut();
            let key = arg(1);
            let at = v.iter().position(|(k, _)| k.eq(&key));
            match name {
                "count" => Value::Int(v.len() as i32),
                "getat" => v.get(idx(1)).ok_or("index out of range")?.1.clone(),
                "getpropat" => v.get(idx(1)).ok_or("index out of range")?.0.clone(),
                "getprop" => v[at.ok_or("missing property")?].1.clone(),
                "getaprop" => at.map_or(Value::Void, |i| v[i].1.clone()),
                "getlast" => v.last().map_or(Value::Void, |x| x.1.clone()),
                "setat" => { v.get_mut(idx(1)).ok_or("index out of range")?.1 = arg(2); Value::Void }
                "setaprop" if at.is_some() => { v[at.unwrap()].1 = arg(2); Value::Void }
                "addprop" | "setaprop" => { if l.sorted.get() { insert_sorted(&mut v, (key, arg(2)), |x| &x.0) } else { v.push((key, arg(2))) } Value::Void }
                "deleteat" => { if idx(1) >= v.len() { return Err("index out of range") } v.remove(idx(1)); Value::Void }
                "deleteprop" => { if let Some(i) = at { v.remove(i); } Value::Void }
                "findpos" => at.map_or(Value::Void, |i| Value::Int(i as i32 + 1)),
                "getpos" => Value::Int(v.iter().position(|x| x.1.eq(&key)).map_or(0, |i| i as i32 + 1)),
                "findposnear" => Value::Int(v.iter().position(|x| x.0.order(&key) != Ordering::Less).unwrap_or(v.len()) as i32 + 1),
                "sort" => { v.sort_by(|x, y| x.0.order(&y.0)); l.sorted.set(true); Value::Void }
                _ => return Err("not applicable to a property list"),
            }
        }
        Some(Value::Rect(r)) => match name { "getat" => Value::Int(*r.get(idx(1)).ok_or("index out of range")?), "count" => Value::Int(4), _ => return Err("not applicable to a rect") },
        Some(Value::Point(r)) => match name { "getat" => Value::Int(*r.get(idx(1)).ok_or("index out of range")?), "count" => Value::Int(2), _ => return Err("not applicable to a point") },
        _ if name == "getaprop" => Value::Void,
        _ if name == "count" => Value::Int(0),
        _ => return Err("not a list"),
    })
}
