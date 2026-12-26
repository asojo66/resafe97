//! Lingo values and their conversion and comparison rules.
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

/// Cast member: (library, number). Libraries start at 1.
pub type MemberId = (u16, u16);

#[derive(Default)]
pub struct List {
    pub v: RefCell<Vec<Value>>,
    /// After `sort`, insertions with `add` keep the order.
    pub sorted: Cell<bool>,
}

#[derive(Default)]
pub struct PropList {
    pub v: RefCell<Vec<(Value, Value)>>,
    pub sorted: Cell<bool>,
}

/// Instance of a parent script.
pub struct Object {
    pub script: Rc<super::parse::Script>,
    pub props: RefCell<HashMap<String, Value>>,
}

#[derive(Clone)]
pub enum Value {
    Void,
    Int(i32),
    Float(f64),
    Str(Rc<str>),
    Sym(Rc<str>),
    List(Rc<List>),
    Props(Rc<PropList>),
    Object(Rc<Object>),
    Script(MemberId),
    Member(MemberId),
    Sprite(usize),
    Sound(usize),
    CastLib(u16),
    Rect([i32; 4]),
    Point([i32; 2]),
    Xtra(Rc<str>),
    /// Instance of an Xtra, by identifier.
    Instance(usize),
    Stage,
}
use Value::*;

pub fn s(v: &str) -> Value {
    Str(v.into())
}
pub fn b(v: bool) -> Value {
    Int(v as i32)
}

impl Value {
    pub fn list(v: Vec<Value>) -> Value {
        List(Rc::new(self::List { v: RefCell::new(v), sorted: Cell::new(false) }))
    }
    pub fn props(v: Vec<(Value, Value)>) -> Value {
        Props(Rc::new(PropList { v: RefCell::new(v), sorted: Cell::new(false) }))
    }
    pub fn is_void(&self) -> bool {
        matches!(self, Void)
    }

    pub fn num(&self) -> Option<f64> {
        match self {
            Int(i) => Some(*i as f64),
            Float(f) => Some(*f),
            Str(t) => t.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn float(&self) -> f64 {
        self.num().unwrap_or(0.0)
    }
    pub fn int(&self) -> i32 {
        match self {
            Int(i) => *i,
            Member((l, n)) => if *l <= 1 { *n as i32 } else { (*l as i32) << 16 | *n as i32 },
            Sprite(n) | Sound(n) => *n as i32,
            CastLib(n) => *n as i32,
            v => v.num().map_or(0, |f| f.round() as i32),
        }
    }
    pub fn truth(&self) -> bool {
        match self {
            Float(f) => *f != 0.0,
            v => v.int() != 0,
        }
    }

    pub fn text(&self) -> String {
        match self {
            Void => String::new(),
            Int(i) => i.to_string(),
            Float(f) => format!("{f:.4}"),
            Str(t) => t.to_string(),
            Sym(t) => t.to_string(),
            v => v.repr(),
        }
    }

    /// Like `text`, but with strings in quotes (list contents).
    pub fn repr(&self) -> String {
        let join = |v: Vec<String>| v.join(", ");
        match self {
            Void => "VOID".into(),
            Str(t) => format!("\"{t}\""),
            Sym(t) => format!("#{t}"),
            List(l) => format!("[{}]", join(l.v.borrow().iter().map(|v| v.repr()).collect())),
            Props(l) if l.v.borrow().is_empty() => "[:]".into(),
            Props(l) => format!("[{}]", join(l.v.borrow().iter().map(|(k, v)| format!("{}: {}", k.repr(), v.repr())).collect())),
            Object(o) => format!("<offspring \"{}\">", o.script.name),
            Script((l, n)) => format!("(script {n} of castLib {l})"),
            Member((l, n)) => format!("(member {n} of castLib {l})"),
            Sprite(n) => format!("(sprite {n})"),
            Sound(n) => format!("(sound {n})"),
            CastLib(n) => format!("(castLib {n})"),
            Rect([l, t, r, b]) => format!("rect({l}, {t}, {r}, {b})"),
            Point([x, y]) => format!("point({x}, {y})"),
            Xtra(n) => format!("(xtra \"{n}\")"),
            Instance(n) => format!("<Xtra child {n}>"),
            Stage => "(the stage)".into(),
            v => v.text(),
        }
    }

    pub fn eq(&self, o: &Value) -> bool {
        match (self, o) {
            (Void, Void) => true,
            (Void, Int(0)) | (Int(0), Void) => true,
            (Str(a), Str(b)) => a.eq_ignore_ascii_case(b),
            (Sym(a), Sym(b)) => a.eq_ignore_ascii_case(b),
            (List(a), List(b)) => Rc::ptr_eq(a, b) || {
                let (a, b) = (a.v.borrow(), b.v.borrow());
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.eq(y))
            },
            (Props(a), Props(b)) => Rc::ptr_eq(a, b) || {
                let (a, b) = (a.v.borrow(), b.v.borrow());
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.0.eq(&y.0) && x.1.eq(&y.1))
            },
            (Object(a), Object(b)) => Rc::ptr_eq(a, b),
            (Rect(a), Rect(b)) => a == b,
            (Point(a), Point(b)) => a == b,
            (Script(a), Script(b)) => a == b,
            (Member(a), Member(b)) => a == b,
            (Member(_), Int(n)) | (Int(n), Member(_)) => { let m = if let Member(_) = self { self } else { o }; m.int() == *n }
            (Sprite(a), Sprite(b)) => a == b,
            (Instance(a), Instance(b)) => a == b,
            (Stage, Stage) => true,
            (Int(a), Int(b)) => a == b,
            (Int(_) | Float(_), Int(_) | Float(_)) => self.float() == o.float(),
            // number against string: numeric if the string allows it
            (Str(_), Int(_) | Float(_)) | (Int(_) | Float(_), Str(_)) => match (self.num(), o.num()) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            },
            _ => false,
        }
    }

    pub fn order(&self, o: &Value) -> Ordering {
        match (self, o) {
            (Str(a) | Sym(a), Str(b) | Sym(b)) => a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()),
            _ => match (self.num(), o.num()) {
                (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
                (None, None) => Ordering::Equal,
                // numbers go before strings
                (a, _) => if a.is_some() || self.is_void() { Ordering::Less } else { Ordering::Greater },
            },
        }
    }
}
