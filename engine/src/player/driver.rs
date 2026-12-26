//! Drives a windowless game with text commands: used by `play` and by the tests.
//!   wait S | move X Y | click X Y | rclick X Y | drag X1 Y1 X2 Y2 | key C | hold CODE S | ctrl C | esc | until EXPR | do LINGO | print EXPR | shot F.png
//!   sprites | hot | hs N (hotspot) | sp N (sprite) | cast MEMBER | movie Rxx PUZZLE | goto Rxx NODE | at S click X Y | at S shot F.png
use super::{assets::Files, platform::*, *};
use std::cell::RefCell;

pub struct Driver {
    pub p: Player,
    pub v: Shared,
    pub errors: Vec<String>,
    data: std::path::PathBuf,
}

/// Shortest path between nodes: (hotspot to click, room, node).
fn path(data: &std::path::Path, from: (String, u32), to: (String, u32)) -> Option<Vec<(u16, String, u32)>> {
    let rooms = crate::rooms::load(data).ok()?;
    let files = Files::new(data).ok()?;
    let mut panos = std::collections::HashMap::new();
    let mut prev = std::collections::HashMap::new();
    let mut queue = std::collections::VecDeque::from([from.clone()]);
    while let Some(at) = queue.pop_front() {
        if at == to {
            let (mut out, mut k) = (vec![], at);
            while k != from { let (h, p): &(u16, (String, u32)) = &prev[&k]; out.push((*h, k.0.clone(), k.1)); k = p.clone() }
            out.reverse();
            return Some(out);
        }
        let pano = panos.entry(at.0.clone()).or_insert_with(|| crate::pano::PanoMovie::open(&files.find(&format!("D:\\MEDIA\\{0}\\{0}.MOV", at.0), "").unwrap()).unwrap());
        let Some(n) = pano.node(at.1) else { continue };
        for h in &n.hotspots {
            let next = if h.kind == "link" { n.links.iter().find(|l| l.id as u32 == h.link).map(|l| (at.0.clone(), l.node)) } else {
                rooms.get(&at.0).and_then(|r| r.hotspots.get(&h.id.to_string())).and_then(|a| Some((if h.kind == "cmov" { a.filename.clone()? } else { at.0.clone() }, a.node?)))
            };
            if let Some(x) = next { if x != from && !prev.contains_key(&x) { prev.insert(x.clone(), (h.id, at.clone())); queue.push_back(x) } }
        }
    }
    None
}

impl Driver {
    pub fn new(data: &std::path::Path, save: std::path::PathBuf) -> Result<Driver, String> {
        let v: Shared = Rc::new(RefCell::new(Virtual::new(save)));
        Ok(Driver { p: Player::new(Files::new(data)?, Box::new(v.clone()))?, v, errors: vec![], data: data.into() })
    }

    fn run(&mut self, secs: f64) {
        let end = self.v.borrow().time + secs;
        while self.v.borrow().time < end && !self.p.quit { self.p.step() }
    }

    fn events(&mut self, e: Vec<Event>) {
        self.v.borrow_mut().script.extend(e);
        while !self.v.borrow().script.is_empty() && !self.p.quit { self.p.step() }
    }

    /// Room and node where the player is.
    pub fn place(&mut self) -> (String, u32) { let r = self.p.probe("gSceneName").text(); (r, self.p.pano_state().map_or(0, |x| x.0)) }

    /// Runs several commands, one per line.
    pub fn script(&mut self, text: &str) { text.lines().for_each(|l| self.line(l.trim())) }

    pub fn line(&mut self, line: &str) {
        let (c, r) = line.split_once(' ').unwrap_or((line, ""));
        let n: Vec<i32> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        match c {
            "" | "#" => {}
            "wait" => self.run(r.parse().unwrap()),
            "move" => self.events(vec![Event::Move(n[0], n[1])]),
            "click" => { self.events(vec![Event::Move(n[0], n[1]), Event::Down, Event::Move(n[0], n[1]), Event::Move(n[0], n[1]), Event::Up]); self.run(0.4) }
            "rclick" => { self.events(vec![Event::Move(n[0], n[1]), Event::RightDown, Event::Move(n[0], n[1]), Event::Move(n[0], n[1]), Event::RightUp]); self.run(0.2) }
            // keeps a key down: 16 and 17 zoom, 37 to 40 turn
            "hold" => {
                self.events(vec![Event::Key { ch: '\0', code: n[0], cmd: false, alt: false }]);
                self.run(r.split_whitespace().nth(1).unwrap().parse().unwrap());
                self.events(vec![Event::KeyUp(n[0])]);
            }
            "drag" => {
                let mut e = vec![Event::Move(n[0], n[1]), Event::Down];
                for k in 1..=20 { e.push(Event::Move(n[0] + (n[2] - n[0]) * k / 20, n[1] + (n[3] - n[1]) * k / 20)) }
                e.push(Event::Up);
                self.events(e)
            }
            "ctrl" => { let c = r.chars().next().unwrap(); let k = c.to_ascii_uppercase() as i32; self.events(vec![Event::Key { ch: '\0', code: 17, cmd: true, alt: false }, Event::Key { ch: c, code: k, cmd: true, alt: false }, Event::KeyUp(k), Event::KeyUp(17)]) }
            "key" => { let c = r.chars().next().unwrap(); self.events(vec![Event::Key { ch: c, code: c.to_ascii_uppercase() as i32, cmd: false, alt: false }, Event::KeyUp(c.to_ascii_uppercase() as i32)]) }
            "esc" => self.events(vec![Event::Key { ch: '\u{1b}', code: 27, cmd: false, alt: false }, Event::Move(0, 0), Event::Move(0, 0), Event::KeyUp(27)]),
            "until" => {
                let end = self.v.borrow().time + 60.0;
                while !self.p.probe(r).truth() && self.v.borrow().time < end && !self.p.quit { self.p.step() }
                if !self.p.probe(r).truth() { self.errors.push(format!("not true: {r}")) }
            }
            "hot" => println!("  {:?}", self.p.hotspots()),
            "hs" => match self.p.face(n[0] as u16) {
                Some((x, y)) => { self.events(vec![Event::Move(x, y), Event::Down, Event::Move(x, y), Event::Move(x, y), Event::Up]); self.run(0.5) }
                None => self.errors.push(format!("hotspot {} out of sight", n[0])),
            },
            "goto" => {
                let (a, b) = r.split_once(' ').unwrap();
                let to = (a.to_string(), b.parse().unwrap());
                match path(&self.data.clone(), self.place(), to.clone()) {
                    None => { let m = format!("no way from {:?} to {to:?}", self.place()); self.errors.push(m) }
                    Some(way) => for (h, room, node) in way {
                        let Some((x, y)) = self.p.face(h) else { self.errors.push(format!("cannot see hotspot {h}")); break };
                        self.events(vec![Event::Move(x, y), Event::Down, Event::Move(x, y), Event::Move(x, y), Event::Up]);
                        let end = self.v.borrow().time + 15.0;
                        while self.place() != (room.clone(), node) && self.v.borrow().time < end && !self.p.quit { self.p.step() }
                        self.run(0.3);
                        if self.place() != (room.clone(), node) { let m = format!("hotspot {h} should lead to {room} {node} but we are in {:?} {:?}", self.place(), self.p.frame_label()); self.errors.push(m); break }
                    },
                }
            }
            // opens a puzzle the way the game does
            "movie" => {
                let (a, b) = r.split_once(' ').unwrap();
                self.p.globals.insert("gmovietoplay".into(), crate::lingo::value::s(&format!("D:\\MEDIA\\{a}\\{b}.DXR")));
                self.p.command("go(label(\"PLAYMOVIE\"))");
                self.run(4.0);
            }
            // clicks the centre of a sprite, by number or by member name
            "sp" | "cast" => {
                let c = if c == "sp" { n[0] as usize } else { (1..self.p.ch.len()).find(|&c| self.p.member(self.p.ch[c].member).is_some_and(|m| m.name.eq_ignore_ascii_case(r))).unwrap_or(0) };
                if c == 0 { self.errors.push(format!("not there: {r}")); return }
                let q = self.p.rect(c);
                let (x, y) = ((q[0] + q[2]) / 2, (q[1] + q[3]) / 2);
                let (x, y) = if self.p.hit(c, x, y) { (x, y) } else { (q[0]..q[2]).flat_map(|x| (q[1]..q[3]).map(move |y| (x, y))).find(|&(x, y)| self.p.hit(c, x, y)).unwrap_or((x, y)) };
                if self.p.sprite_at(x, y) != c { self.errors.push(format!("sprite {} covers {c}", self.p.sprite_at(x, y))) }
                self.events(vec![Event::Move(x, y), Event::Down, Event::Move(x, y), Event::Move(x, y), Event::Up]);
                self.run(0.5)
            }
            // "at S click X Y" or "at S shot F.png": happens in S seconds, even if a script is blocking
            "at" => {
                let w: Vec<&str> = r.split_whitespace().collect();
                let t = self.v.borrow().time + w[0].parse::<f64>().unwrap();
                let mut v = self.v.borrow_mut();
                if w[1] == "shot" { v.later.push((t, Later::Shot(w[2].into()))) } else {
                    let n: Vec<i32> = w[2..].iter().map(|x| x.parse().unwrap()).collect();
                    for (k, e) in [Event::Move(n[0], n[1]), Event::Down, Event::Up].into_iter().enumerate() { v.later.push((t + k as f64 * 0.1, Later::Event(e))) }
                }
            }
            "do" => self.p.command(r),
            "print" => { let x = self.p.probe(r).repr(); println!("{r} = {x}") }
            "shot" => {
                save_png(r.as_ref(), &self.p.fb).unwrap();
            }
            "sprites" => for c in 1..self.p.ch.len() {
                let s = &self.p.ch[c];
                if s.member.1 == 0 { continue }
                let m = self.p.member(s.member);
                println!("  {c:2} {:?} {:?} type {} ink {} {}{}{}", s.member, self.p.rect(c), m.map_or(0, |m| m.kind), s.ink, m.map_or("?", |m| &m.name), if self.p.active(c) { " *" } else { "" }, if s.visible { "" } else { " (hidden)" });
            },
            _ => self.errors.push(format!("unknown command: {line}")),
        }
    }
}
