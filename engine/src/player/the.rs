//! Properties: `the X` and `the X of Y`.
use super::*;

/// Unit of `movieTime`: 1/60 s.
fn ticks(t: f64) -> Value { Value::Int((t * 60.0 + 1e-6).floor() as i32) }

fn number(f: f64) -> Value { if f.fract() == 0.0 { Value::Int(f as i32) } else { Value::Float(f) } }

impl Player {
    fn modifier(&self, code: i32, last: bool) -> bool { self.input.keys.contains(&code) || last && self.plat.now() < self.input.held }

    pub(super) fn get_the(&mut self, p: &str, of: Option<Value>) -> Value {
        match of {
            None | Some(Value::Stage) => self.get_global(p),
            Some(Value::Sprite(c)) => self.get_sprite(p, c),
            Some(Value::Member(id)) => self.get_member(p, id),
            Some(Value::Script(id)) => self.get_member(p, id),
            Some(Value::Sound(c)) => Value::Int((self.sound_volume.get(&c).copied().unwrap_or(1.0) * 255.0).round() as i32),
            Some(Value::Rect(r)) => match p { "left" => Value::Int(r[0]), "top" => Value::Int(r[1]), "right" => Value::Int(r[2]), "bottom" => Value::Int(r[3]), "width" => Value::Int(r[2] - r[0]), "height" => Value::Int(r[3] - r[1]), _ => self.unknown(p, "rect") },
            Some(Value::Point(q)) => match p { "loch" => Value::Int(q[0]), "locv" => Value::Int(q[1]), _ => self.unknown(p, "point") },
            Some(Value::Xtra(n)) if p == "name" => Value::Str(n),
            Some(Value::CastLib(n)) => match p { "number" => Value::Int(n as i32), "name" => s(&self.lib(n).map_or(String::new(), |l| l.name.clone())), _ => self.unknown(p, "castLib") },
            Some(Value::Object(o)) => o.props.borrow().get(p).cloned().unwrap_or(Value::Void),
            Some(v) => self.unknown(p, &v.repr()),
        }
    }

    fn unknown(&mut self, p: &str, of: &str) -> Value {
        self.note(format!("unknown property: the {p} of {of}"));
        Value::Void
    }

    fn get_global(&mut self, p: &str) -> Value {
        match p {
            "frame" => Value::Int(self.frame as i32),
            "framelabel" => self.frame_label().map_or(Value::Int(0), s),
            "moviename" => s(&format!("{}.DXR", self.movie.name)),
            "moviepath" | "pathname" => s(&match (self.movie.name.as_str(), self.movie.room.as_str()) {
                ("SC_ENG", _) => "C:\\SAFE\\".into(),
                (_, "") => "C:\\SAFE\\SC_DATA\\".into(),
                (_, r) => format!("D:\\MEDIA\\{r}\\"),
            }),
            "mouseh" => { self.soft_pump(); Value::Int(self.input.mouse.0) }
            "mousev" => { self.soft_pump(); Value::Int(self.input.mouse.1) }
            "mousedown" | "stilldown" => { self.soft_pump(); b(self.input.down) }
            "mouseup" => { self.soft_pump(); b(!self.input.down) }
            "rightmousedown" => { self.soft_pump(); b(self.input.right) }
            "clickon" => Value::Int(self.click_on as i32),
            "clickloc" => Value::Point([self.click_loc.0, self.click_loc.1]),
            "doubleclick" => b(self.double_click),
            "key" => { self.soft_pump(); s(&self.input.key.to_string()) }
            "keycode" => Value::Int(self.input.code),
            "commanddown" | "controldown" => { self.soft_pump(); b(self.modifier(17, self.input.cmd)) }
            "optiondown" => b(self.modifier(18, self.input.alt)),
            "shiftdown" => b(self.input.keys.contains(&16)),
            "ticks" => { self.soft_pump(); Value::Int((self.plat.now() * 60.0) as i32) }
            "timer" => { self.soft_pump(); Value::Int(((self.plat.now() - self.timer) * 60.0) as i32) }
            "updatelock" => b(self.update_lock),
            "soundlevel" => Value::Int(self.sound_level),
            "machinetype" => Value::Int(256),
            "colordepth" => Value::Int(32),
            "freebytes" => Value::Int(64 << 20),
            "quicktimepresent" => Value::Int(1),
            "runmode" => s("Projector"),
            "stage" => Value::Stage,
            "stagetop" | "stageleft" => Value::Int(0),
            "stageright" => Value::Int(STAGE.0 as i32),
            "stagebottom" => Value::Int(STAGE.1 as i32),
            "number of xtras" => Value::Int(builtins::XTRAS.len() as i32),
            "number of castlibs" => Value::Int(self.movie.libs.len() as i32),
            "mousedownscript" => s(&self.mouse_script),
            "keydownscript" => s(&self.key_script),
            "mouseline" => {
                let (x, y) = self.input.mouse;
                let c = (1..self.ch.len()).rev().find(|&c| self.member(self.ch[c].member).is_some_and(|m| m.kind == kind::TEXT) && self.hit(c, x, y));
                let Some(c) = c else { return Value::Int(-1) };
                let id = self.ch[c].member;
                let line = self.text_of(id).line.max(1);
                Value::Int((y - self.rect(c)[1] + self.scroll_top(id)) / line + 1)
            }
            _ => self.unknown(p, "(global)"),
        }
    }

    pub(super) fn text_of(&self, id: MemberId) -> crate::director::Text {
        self.lib(id.0).map(|l| l.file.text(l.index, id.1)).unwrap_or_default()
    }
    pub(super) fn scroll_top(&self, id: MemberId) -> i32 {
        self.lib(id.0).and_then(|l| l.file.scroll.borrow().get(&(l.index, id.1)).copied()).unwrap_or(0)
    }
    pub(super) fn set_scroll(&mut self, id: MemberId, v: i32) {
        let t = self.text_of(id);
        let max = interp::count(&t.text, Chunk::Line) as i32 * t.line;
        if let Some(l) = self.lib(id.0) { l.file.scroll.borrow_mut().insert((l.index, id.1), v.min(max - t.line).max(0)); }
    }

    fn get_sprite(&mut self, p: &str, c: usize) -> Value {
        let r = self.rect(c);
        let s = &self.ch[c];
        match p {
            "loch" => Value::Int(s.loc.0),
            "locv" => Value::Int(s.loc.1),
            "loc" => Value::Point([s.loc.0, s.loc.1]),
            "left" => Value::Int(r[0]),
            "top" => Value::Int(r[1]),
            "right" => Value::Int(r[2]),
            "bottom" => Value::Int(r[3]),
            "rect" => Value::Rect(r),
            "width" => Value::Int(s.size.0),
            "height" => Value::Int(s.size.1),
            "member" => Value::Member(s.member),
            "membernum" => Value::Int(s.member.1 as i32),
            "castnum" => Value::Int(Value::Member(s.member).int()),
            "castlibnum" => Value::Int(s.member.0 as i32),
            "ink" => Value::Int(s.ink as i32),
            "puppet" => b(s.puppet),
            "visible" => b(s.visible),
            "trails" => b(s.trails),
            "type" => Value::Int(if s.member.1 == 0 { 0 } else { 16 }),
            "immediate" => Value::Int(0),
            "scriptnum" => Value::Int(s.script.1 as i32),
            "movietime" => { self.soft_pump(); ticks(self.video_time(c)) }
            "movierate" => {
                self.soft_pump();
                self.tick_videos();
                number(self.ch[c].video.as_ref().map_or(0.0, |v| v.rate))
            }
            "stoptime" => ticks(s.video.as_ref().map_or(0.0, |v| v.clip.duration)),
            "starttime" => Value::Int(0),
            _ => self.unknown(p, "sprite"),
        }
    }

    fn get_member(&mut self, p: &str, id: MemberId) -> Value {
        let Some(m) = self.member(id) else {
            return match p { "number" | "membernum" => Value::Int(-1), "name" | "text" => s(""), _ => { self.note(format!("the {p} of a missing member {id:?}")); Value::Void } };
        };
        match p {
            "number" => Value::Int(Value::Member(id).int()),
            "membernum" => Value::Int(id.1 as i32),
            "castlibnum" => Value::Int(id.0 as i32),
            "name" => s(&m.name),
            "width" => Value::Int(m.size.0),
            "height" => Value::Int(m.size.1),
            "text" => s(&self.text_of(id).text),
            "scrolltop" => Value::Int(self.scroll_top(id)),
            "duration" => self.clip(id).map_or(Value::Int(0), |c| ticks(c.duration)),
            "picture" => Value::Member(id),
            "scripttext" => Value::Script(id),
            "filename" => s(&format!("{}{}", m.file.0, m.file.1)),
            _ => self.unknown(p, "member"),
        }
    }

    pub(super) fn set_the(&mut self, p: &str, of: Option<Value>, v: Value) {
        match of {
            None | Some(Value::Stage) => match p {
                "updatelock" => self.update_lock = v.truth(),
                "soundlevel" => { self.sound_level = v.int().clamp(0, 7); self.refresh_volume() }
                "mousedownscript" => self.mouse_script = v.text(),
                "keydownscript" => self.key_script = v.text(),
                "timer" => self.timer = self.plat.now() - v.float() / 60.0,
                "exitlock" | "centerstage" | "searchpath" | "updatemovieenabled" => {}
                _ => { self.unknown(p, "(global, set)"); }
            },
            Some(Value::Sprite(c)) => self.set_sprite(p, c, v),
            Some(Value::Member(id)) => self.set_member_prop(p, id, v),
            Some(Value::Sound(c)) => { self.sound_volume.insert(c, v.int().clamp(0, 255) as f32 / 255.0); self.refresh_volume() }
            Some(Value::Object(o)) => { o.props.borrow_mut().insert(p.into(), v); }
            // external casts are already opened when each movie loads
            Some(Value::CastLib(_)) => {}
            Some(o) => { self.unknown(p, &format!("{} (set)", o.repr())); }
        }
    }

    fn set_sprite(&mut self, p: &str, c: usize, v: Value) {
        let n = v.int();
        match p {
            "member" => { let id = self.find_member(&v, None); self.set_member(c, id) }
            "membernum" => { let lib = if n > 0xFFFF { (n >> 16) as u16 } else { self.ch[c].member.0.max(1) }; self.set_member(c, (lib, n as u16)) }
            "castnum" => { let lib = if n > 0xFFFF { (n >> 16) as u16 } else { 1 }; self.set_member(c, (lib, n as u16)) }
            "movietime" => self.set_time(c, v.float() / 60.0),
            "movierate" => self.set_rate(c, v.float()),
            "cursor" => self.ch[c].cursor = if matches!(v, Value::List(_)) || n > 0 { Some(v) } else { None },
            "rect" => if let Value::Rect(r) = v {
                let s = &mut self.ch[c];
                s.size = (r[2] - r[0], r[3] - r[1]);
                s.stretch = true;
                s.loc = (r[0], r[1]);
                // the scaled registration point separates `loc` from the corner
                let q = self.rect(c);
                self.ch[c].loc = (2 * r[0] - q[0], 2 * r[1] - q[1]);
            },
            _ => {
                let s = &mut self.ch[c];
                match p {
                    "loch" => s.loc.0 = n,
                    "locv" => s.loc.1 = n,
                    "loc" => if let Value::Point(q) = v { s.loc = (q[0], q[1]) },
                    "width" => { s.size.0 = n.max(0); s.stretch = true }
                    "height" => { s.size.1 = n.max(0); s.stretch = true }
                    "ink" => s.ink = n as u8,
                    "puppet" => s.puppet = v.truth(),
                    "visible" => s.visible = v.truth(),
                    "trails" => s.trails = v.truth(),
                    "stretch" => s.stretch = v.truth(),
                    "immediate" => {}
                    _ => { self.unknown(p, "sprite (set)"); }
                }
            }
        }
    }

    fn set_member_prop(&mut self, p: &str, id: MemberId, v: Value) {
        if self.member(id).is_none() { return self.note(format!("set the {p} of a missing member {id:?}")) }
        let l = self.lib(id.0).unwrap().clone();
        match p {
            "text" => l.file.set_text(l.index, id.1, v.text()),
            "scrolltop" => self.set_scroll(id, v.int()),
            "filename" => {
                l.file.linked.borrow_mut().insert((l.index, id.1), v.text());
                for c in 1..self.ch.len() { if self.ch[c].member == id { self.drop_video(c); self.sync_video(c) } }
            }
            "loop" | "picture" | "textalign" => {}
            _ => { self.unknown(p, "member (set)"); }
        }
    }
}
