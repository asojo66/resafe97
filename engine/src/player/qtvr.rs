//! The QuickTime VR Xtra: panoramas and object movies.
use super::*;
use crate::{pano::{self, NodeImage, PanoMovie, View}, video::Navg};

/// Usual field of view, in degrees.
pub const FOV: f32 = 56.0;

pub enum Kind {
    Pano { movie: PanoMovie, node: u32, img: Rc<NodeImage>, view: View },
    Obj { clip: Rc<Clip>, reel: Reel, nav: Navg, h: f64, v: f64 },
}

#[derive(Default)]
pub struct Qtvr {
    pub kind: Option<Kind>,
    pub rect: [i32; 4],
    pub visible: bool,
    /// Director movie it is drawn on.
    pub on: String,
    swing: bool,
    speed: f64,
    handler: String,
    /// View on screen, where the animated swing starts.
    shown: Option<View>,
    drag: Option<Drag>,
    pub ver: u64,
    /// Panorama already projected, and the view it corresponds to.
    pub buf: Vec<u32>,
    drawn: Option<(u32, View)>,
}

struct Drag { x: i32, y: i32, moved: bool, last: f64 }

impl Qtvr {
    pub fn size(&self) -> (usize, usize) {
        (((self.rect[2] - self.rect[0]).max(1) as usize) * SCALE, ((self.rect[3] - self.rect[1]).max(1) as usize) * SCALE)
    }

    /// Projects the panorama if the view has changed.
    pub fn project(&mut self) {
        let (w, h) = self.size();
        let Some(Kind::Pano { node, img, view, .. }) = &self.kind else { return };
        if self.drawn == Some((*node, *view)) && self.buf.len() == w * h { return }
        self.buf.resize(w * h, 0);
        pano::render(img, *view, &mut self.buf, w, w, h);
        self.drawn = Some((*node, *view));
        self.ver += 1;
    }

    fn set_view(&mut self, f: impl Fn(&mut View)) {
        if let Some(Kind::Pano { movie, view, .. }) = &mut self.kind { f(view); *view = view.clamp(movie.vpan) }
    }

    fn goto(&mut self, id: u32) -> Result<(), String> {
        if let Some(Kind::Pano { movie, node, img, .. }) = &mut self.kind {
            if *node != id { *img = Rc::new(movie.load(id)?); *node = id }
        }
        Ok(())
    }

    fn turn(&mut self, dh: f64, dv: f64) {
        if let Some(Kind::Obj { clip, reel, nav, h, v }) = &mut self.kind {
            (*h, *v) = nav.clamp(*h + dh, *v + dv);
            if clip.seek(reel, nav.index(*h, *v)).unwrap_or(false) { self.ver += 1 }
        }
    }

    fn inside(&self, (x, y): (i32, i32)) -> bool {
        let r = self.rect;
        x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
    }

    fn pick(&self, (x, y): (i32, i32)) -> u16 {
        let Some(Kind::Pano { img, view, .. }) = &self.kind else { return 0 };
        let (w, h) = self.size();
        pano::pick(img, *view, w, h, ((x - self.rect[0]) * SCALE as i32) as f32 + 1.0, ((y - self.rect[1]) * SCALE as i32) as f32 + 1.0) as u16
    }
}

impl Player {
    fn q(&mut self, i: usize) -> Option<&mut Qtvr> {
        match self.instances.get_mut(i) { Some(Instance::Qtvr(q)) => Some(q), _ => None }
    }

    /// Panoramas and objects visible in the current movie.
    pub(super) fn qtvr_visible(&self) -> Vec<usize> {
        (0..self.instances.len()).filter(|&i| matches!(&self.instances[i], Instance::Qtvr(q) if q.visible && q.kind.is_some() && q.on == self.movie.name)).collect()
    }

    pub fn qtvr(&self, i: usize) -> Option<&Qtvr> {
        match self.instances.get(i) { Some(Instance::Qtvr(q)) => Some(q), _ => None }
    }

    /// State of the panorama in sight: (node, view, hotspots with their point on screen).
    pub fn pano_state(&self) -> Option<(u32, View)> {
        self.qtvr_visible().into_iter().find_map(|i| match &self.qtvr(i)?.kind { Some(Kind::Pano { node, view, .. }) => Some((*node, *view)), _ => None })
    }

    /// Hotspots of the current node: (id, type).
    pub fn hotspots(&self) -> Vec<(u16, String)> {
        self.qtvr_visible().into_iter().filter_map(|i| match &self.qtvr(i)?.kind {
            Some(Kind::Pano { movie, node, .. }) => Some(movie.node(*node)?.hotspots.iter().map(|h| (h.id, h.kind.clone())).collect::<Vec<_>>()),
            _ => None,
        }).flatten().collect()
    }

    /// Turns the view towards a hotspot and returns a screen point that lies on it.
    pub fn face(&mut self, id: u16) -> Option<(i32, i32)> {
        let i = self.qtvr_visible().into_iter().find(|&i| matches!(self.qtvr(i).unwrap().kind, Some(Kind::Pano { .. })))?;
        let q = self.q(i)?;
        let Some(Kind::Pano { img, .. }) = &q.kind else { return None };
        let at: Vec<usize> = (0..img.hot.len()).filter(|&k| img.hot[k] as u16 == id).collect();
        // a pixel of the hotspot, not its centre: it may be concave or cross the edge
        let k = *at.get(at.len() / 2)?;
        let (pan, up) = (360.0 - (k % img.w) as f32 * 360.0 / img.w as f32, (img.h as f32 / 2.0 - (k / img.w) as f32) * std::f32::consts::TAU / img.w as f32);
        q.set_view(|v| { v.pan = pan; v.tilt = up.atan().to_degrees() });
        let r = q.rect;
        let mut best = None;
        for y in (r[1] + 6..r[3] - 6).step_by(3) {
            for x in (r[0] + 6..r[2] - 6).step_by(3) {
                if q.pick((x, y)) != id { continue }
                // an inner point is better
                let n = [(-5, 0), (5, 0), (0, -5), (0, 5)].iter().filter(|(a, b)| q.pick((x + a, y + b)) == id).count() as i32;
                let score = n * 1000 - (x - 320).abs() - (y - 175).abs();
                if best.is_none_or(|b: (i32, _)| score > b.0) { best = Some((score, (x, y))) }
            }
        }
        self.render();
        best.map(|b| b.1)
    }

    fn qtvr_open(&mut self, i: usize, file: &str, rect: &str, visible: bool) -> Result<(), String> {
        let path = self.files.find(file, &self.movie.room).ok_or_else(|| format!("cannot find {file}"))?;
        let r: Vec<i32> = rect.split(',').map(|v| v.trim().parse().unwrap_or(0)).collect();
        let r: [i32; 4] = r.try_into().map_err(|_| "invalid rectangle".to_string())?;
        let kind = match PanoMovie::open(&path) {
            Ok(m) => {
                let n = m.nodes.first().ok_or("panorama without nodes")?;
                let (node, img) = (n.id, Rc::new(m.load(n.id)?));
                let view = View { fov: self.zoom, ..n.view }.clamp(m.vpan);
                Kind::Pano { movie: m, node, img, view }
            }
            Err(_) => {
                let clip = self.open_clip(path.clone()).ok_or("unreadable movie")?;
                let mut reel = clip.reel()?.ok_or("movie without a picture")?;
                // DUMMY.MOV and the like carry no navigation data: a single view
                let nav = clip.navg().unwrap_or(Navg { cols: 1, rows: 1, fov: 1.0, h: (0.0, 0.0), v: (0.0, 0.0), start: (0.0, 0.0) });
                let (h, v) = nav.clamp(nav.start.0, nav.start.1);
                clip.seek(&mut reel, nav.index(h, v))?;
                Kind::Obj { clip, reel, nav, h, v }
            }
        };
        let on = self.movie.name.clone();
        let q = self.q(i).ok_or("invalid instance")?;
        *q = Qtvr { kind: Some(kind), rect: r, visible, on, ver: q.ver + 1, handler: std::mem::take(&mut q.handler), ..Default::default() };
        if visible { self.show() }
        Ok(())
    }

    fn show(&mut self) {
        self.render();
        self.pump();
    }

    pub(super) fn qtvr_call(&mut self, name: &str, a: &[Value]) -> Value {
        let text = |i: usize| a.get(i).map_or(String::new(), |v| v.text());
        let num = |i: usize| a.get(i).map_or(0.0, |v| v.float());
        let Some(Value::Instance(i)) = a.first().cloned() else { return Value::Int(0) };
        if self.q(i).is_none() { return Value::Int(0) }
        match name {
            "qtvropen" => return match self.qtvr_open(i, &text(1), &text(2), text(3) == "visible") {
                Ok(()) => s(""),
                Err(e) => { self.note(format!("QTVROpen: {e}")); s(&format!("error: {e}")) }
            },
            "qtvrmouseover" => return self.mouse_over(i),
            "qtvrupdate" => { self.qtvr_update(i); return Value::Void }
            "qtvrclose" | "qtvrexitmouseover" => self.grab = None,
            "qtvridle" => { self.keyboard(i); return Value::Void }
            _ => {}
        }
        let mut err = None;
        let zoom = self.zoom;
        let q = self.q(i).unwrap();
        let view = match &q.kind { Some(Kind::Pano { view, .. }) => Some(*view), _ => None };
        let r = match name {
            "isqtvrmovie" => b(q.kind.is_some()),
            "qtvrclose" => { *q = Qtvr { ver: q.ver + 1, ..Default::default() }; Value::Void }
            "qtvrexitmouseover" => { q.drag = None; Value::Void }
            "qtvrgetvisible" => b(q.visible && q.kind.is_some()),
            "qtvrsetvisible" => { q.visible = num(1) != 0.0; Value::Void }
            "qtvrgetqtvrtype" => s(match &q.kind { Some(Kind::Pano { .. }) => "QTVRPanorama", Some(_) => "QTVRObject", None => "" }),
            "qtvrgetnodeid" => match &q.kind { Some(Kind::Pano { node, .. }) => Value::Int(*node as i32), _ => Value::Int(0) },
            "qtvrgetfov" => Value::Float(view.map_or(0.0, |v| v.fov as f64)),
            "qtvrgetpanangle" => Value::Float(match &q.kind { Some(Kind::Obj { h, .. }) => *h, _ => view.map_or(0.0, |v| v.pan as f64) }),
            "qtvrgettiltangle" => Value::Float(match &q.kind { Some(Kind::Obj { v, .. }) => *v, _ => view.map_or(0.0, |v| v.tilt as f64) }),
            "qtvrsetnodeid" => { err = q.goto(num(1) as u32).err(); Value::Void }
            // the scripts only set the usual view or bring back a former one: the player's zoom wins
            "qtvrsetfov" => { q.set_view(|v| v.fov = zoom); Value::Void }
            "qtvrsetpanangle" => { q.set_view(|v| v.pan = num(1) as f32); Value::Void }
            "qtvrsettiltangle" => { q.set_view(|v| v.tilt = num(1) as f32); Value::Void }
            "qtvrsettransitionmode" => { q.swing = text(1) == "swing"; Value::Void }
            "qtvrsettransitionspeed" => { q.speed = num(1); Value::Void }
            "qtvrsetmouseoverhandler" => { q.handler = text(1); Value::Void }
            "qtvrenter" | "qtvrsetquality" | "qtvrsetwarpmode" => Value::Void,
            _ => { err = Some(format!("unknown function: {name}")); Value::Void }
        };
        if let Some(e) = err { self.note(e) }
        r
    }

    fn qtvr_update(&mut self, i: usize) {
        let on = self.movie.name.clone();
        let now = self.plat.now();
        let q = self.q(i).unwrap();
        if q.kind.is_none() { return }
        q.visible = true;
        q.on = on;
        let target = match &q.kind { Some(Kind::Pano { view, .. }) => *view, _ => return self.show() };
        if let (true, Some(from)) = (q.swing, q.shown) {
            // animated swing along the shortest way
            let d = (target.pan - from.pan + 540.0).rem_euclid(360.0) - 180.0;
            // the lift's shaking is made of jumps of tenths of a degree: almost immediate
            let far = d.abs().max((target.tilt - from.tilt).abs()).max((target.fov - from.fov).abs());
            let len = if far < 1.0 { 0.06 } else { (far as f64 / 90.0).clamp(0.3, 1.2) };
            loop {
                let t = ((self.plat.now() - now) / len).min(1.0) as f32;
                let e = t * t * (3.0 - 2.0 * t);
                let v = View { pan: from.pan + d * e, tilt: from.tilt + (target.tilt - from.tilt) * e, fov: from.fov + (target.fov - from.fov) * e };
                self.q(i).unwrap().set_view(|x| *x = v);
                self.show();
                if t >= 1.0 || self.abort { break }
                self.plat.wait(0.004);
            }
            self.q(i).unwrap().set_view(|x| *x = target);
        }
        self.q(i).unwrap().shown = Some(target);
        self.show();
    }

    fn pan(&mut self, i: usize, dp: f32, dt: f32, df: f32) {
        let q = self.q(i).unwrap();
        q.set_view(|v| { v.pan += dp; v.tilt += dt; v.fov += df });
        let Some(Kind::Pano { view, .. }) = &q.kind else { return };
        let view = *view;
        q.shown = Some(view);
        if df != 0.0 { self.zoom = view.fov }
        self.render();
    }

    /// Shift and Control zoom in and out, as in QuickTime VR; the arrows turn.
    fn keyboard(&mut self, i: usize) {
        let dt = self.frame_time();
        let k = |p: &Player, c: i32| p.input.keys.contains(&c) as i32 as f32;
        let zoom = k(self, 17) - k(self, 16);
        let (h, v) = (k(self, 37) - k(self, 39), k(self, 38) - k(self, 40));
        let q = self.q(i).unwrap();
        if zoom == 0.0 && h == 0.0 && v == 0.0 || !q.visible { return }
        let Some(Kind::Pano { view, .. }) = &q.kind else { return };
        let speed = 60.0 * view.fov / 56.0 * dt;
        self.pan(i, h * speed, v * speed, zoom * 40.0 * dt);
    }

    fn frame_time(&mut self) -> f32 {
        let now = self.plat.now();
        let dt = (now - std::mem::replace(&mut self.last_key, now)).clamp(0.0, 0.05);
        dt as f32
    }

    /// One mouse query. Returns 0 or the `action,hotspot` text the game expects.
    fn mouse_over(&mut self, i: usize) -> Value {
        let (mouse, down, now) = (self.input.mouse, self.input.down, self.plat.now());
        let q = self.q(i).unwrap();
        if q.kind.is_none() || !q.visible { return Value::Int(0) }
        if matches!(q.kind, Some(Kind::Obj { .. })) { return self.drag_object(i) }
        if q.drag.is_none() {
            let q = self.qtvr(i).unwrap();
            self.cursor = if q.inside(mouse) && q.pick(mouse) != 0 { Cursor::Hand } else { Cursor::Arrow };
            let Some((x, y, _)) = self.input.press.take() else { return Value::Int(0) };
            if !self.qtvr(i).unwrap().inside((x, y)) { return Value::Int(0) }
            self.q(i).unwrap().drag = Some(Drag { x, y, moved: false, last: now });
            // while dragging, `rollOver` keeps pointing at the panorama
            let rect = self.qtvr(i).unwrap().rect;
            self.grab = (1..self.ch.len()).rev().find(|&c| self.rect(c) == rect).or(Some(1));
            if down { return Value::Int(0) }
        }
        let q = self.q(i).unwrap();
        let d = q.drag.as_mut().unwrap();
        let (dx, dy) = (mouse.0 - d.x, mouse.1 - d.y);
        d.moved |= dx.abs() > 4 || dy.abs() > 4;
        if d.moved && down {
            let dt = (now - std::mem::replace(&mut d.last, now)).min(0.05) as f32;
            let Some(Kind::Pano { view, .. }) = &q.kind else { unreachable!() };
            let k = view.fov / 56.0 * dt;
            // the further from where the button was pressed, the faster
            let v = |d: i32, k: f32| d.signum() as f32 * (d.abs() as f32 * k).min(150.0);
            self.pan(i, -v(dx, 1.0) * k, -v(dy, 0.7) * k, 0.0);
            self.cursor = Cursor::Grab;
            return s("pan ,0");
        }
        d.last = now;
        if down { return Value::Int(0) }
        let d = q.drag.take().unwrap();
        self.grab = None;
        if d.moved { return s("pan ,0") }
        let id = self.qtvr(i).unwrap().pick((d.x, d.y));
        if id == 0 { return Value::Int(0) }
        self.click_hotspot(i, id)
    }

    fn click_hotspot(&mut self, i: usize, id: u16) -> Value {
        let zoom = self.zoom;
        let q = self.q(i).unwrap();
        let Some(Kind::Pano { movie, node, .. }) = &q.kind else { return Value::Int(0) };
        let Some(n) = movie.node(*node) else { return Value::Int(0) };
        let Some(h) = n.hotspots.iter().find(|h| h.id == id) else { return Value::Int(0) };
        let kind = h.kind.clone();
        if kind == "link" {
            let Some(l) = n.links.iter().find(|l| l.id as u32 == h.link).cloned() else { return Value::Int(0) };
            if let Err(e) = q.goto(l.node) { self.note(e); return Value::Int(0) }
            // a link has its own field of view, sometimes 0 (leaving the phone box): the player's is kept
            q.set_view(|v| *v = View { fov: zoom, ..l.view });
            self.qtvr_update(i);
            return s(&format!("jump,{id}"));
        }
        s(&format!("{kind},{id}"))
    }

    /// Turns an object with the mouse: does not return until the button is released.
    fn drag_object(&mut self, i: usize) -> Value {
        let Some((x, y, _)) = self.input.press.take() else { return Value::Int(0) };
        if !self.qtvr(i).unwrap().inside((x, y)) { return Value::Int(0) }
        let mut last = (x, y);
        while self.input.down && !self.abort {
            let m = self.input.mouse;
            let handler = {
                let q = self.q(i).unwrap();
                let (w, h) = ((q.rect[2] - q.rect[0]).max(1) as f64, (q.rect[3] - q.rect[1]).max(1) as f64);
                let fov = match &q.kind { Some(Kind::Obj { nav, .. }) => nav.fov, _ => return Value::Int(0) };
                q.turn(-(m.0 - last.0) as f64 * fov / w, (m.1 - last.1) as f64 * fov / h);
                q.handler.clone()
            };
            last = m;
            self.cursor = Cursor::Grab;
            if !handler.is_empty() { self.run_text(&handler) }
            self.show();
            self.plat.wait(0.008);
        }
        self.cursor = Cursor::Arrow;
        Value::Int(0)
    }
}
