//! Executes the syntax tree.
use super::*;
use std::cmp::Ordering;

pub enum Flow { Next, Return(Value), ExitRepeat, NextRepeat, Abort }

pub struct Frame {
    pub locals: HashMap<Rc<str>, Value>,
    globals: HashMap<Rc<str>, ()>,
    script: Rc<Script>,
    me: Option<Rc<Object>>,
}

impl Player {
    pub(super) fn call(&mut self, s: &Rc<Script>, h: &Rc<Handler>, args: Vec<Value>, me: Option<Rc<Object>>) -> Value {
        if self.abort { return Value::Void }
        if self.depth > 60 {
            self.note(format!("too much recursion in {}", h.name));
            return Value::Void;
        }
        let mut f = Frame { locals: HashMap::new(), globals: h.globals.iter().chain(&s.globals).map(|g| (g.clone(), ())).collect(), script: s.clone(), me };
        let mut args = args.into_iter();
        for p in &h.params { f.locals.insert(p.clone(), args.next().unwrap_or(Value::Void)); }
        self.depth += 1;
        self.trace.push(h.name.clone());
        let r = self.block(&h.body, &mut f);
        self.trace.pop();
        self.depth -= 1;
        if let Flow::Return(v) = r { v } else { Value::Void }
    }

    /// Runs a loose text (`the mouseDownScript`...).
    pub(super) fn run_text(&mut self, t: &str) {
        let mut f = Frame { locals: HashMap::new(), globals: HashMap::new(), script: Rc::new(Script::default()), me: None };
        self.do_text(t, &mut f);
    }

    /// Evaluates an expression with every global in sight (tests).
    pub fn probe(&mut self, t: &str) -> Value {
        let mut f = Frame { locals: HashMap::new(), globals: self.globals.keys().map(|k| (k.clone(), ())).collect(), script: Rc::new(Script::default()), me: None };
        self.value_of(t, &mut f)
    }

    /// Runs a line of Lingo with every global in sight (tests).
    pub fn command(&mut self, t: &str) {
        let mut f = Frame { locals: HashMap::new(), globals: self.globals.keys().map(|k| (k.clone(), ())).collect(), script: Rc::new(Script::default()), me: None };
        self.do_text(t, &mut f);
    }

    /// `do`: shares variables with its caller.
    pub(super) fn do_text(&mut self, t: &str, f: &mut Frame) {
        if t.trim().is_empty() { return }
        let body = match self.parsed.get(t) {
            Some(b) => b.clone(),
            None => match statements(t) {
                Ok(b) => { let b = Rc::new(b); self.parsed.insert(t.into(), b.clone()); b }
                Err(e) => { self.note(format!("do {t:?}: {e}")); return }
            },
        };
        self.block(&body, f);
    }

    /// `value`: evaluates a text as an expression; VOID if it is not one.
    pub(super) fn value_of(&mut self, t: &str, f: &mut Frame) -> Value {
        let e = match self.exprs.get(t) {
            Some(e) => e.clone(),
            None => match expression(t) {
                Ok(e) => { let e = Rc::new(e); if self.exprs.len() < 5000 { self.exprs.insert(t.into(), e.clone()); } e }
                Err(_) => return Value::Void,
            },
        };
        self.eval(&e, f)
    }

    fn block(&mut self, b: &[Stmt], f: &mut Frame) -> Flow {
        for s in b {
            match self.exec(s, f) { Flow::Next => {} other => return other }
            if self.abort { return Flow::Abort }
        }
        Flow::Next
    }

    fn exec(&mut self, s: &Stmt, f: &mut Frame) -> Flow {
        match s {
            Stmt::Expr(e) => { self.eval(e, f); }
            Stmt::Set(t, e) => { let v = self.eval(e, f); self.assign(t, v, f); }
            Stmt::Put(e, how, t) => { let v = self.eval(e, f); self.put(v, *how, t, f); }
            Stmt::Print(e) => { let v = self.eval(e, f); if self.verbose { eprintln!("-- {}", v.repr()) } }
            Stmt::Delete(t) => self.delete(t, f),
            Stmt::If(c, a, b) => { let c = self.eval(c, f).truth(); return self.block(if c { a } else { b }, f) }
            Stmt::While(c, b) => while self.eval(c, f).truth() {
                if self.abort { return Flow::Abort }
                match self.block(b, f) { Flow::Next | Flow::NextRepeat => {} Flow::ExitRepeat => break, x => return x }
            },
            Stmt::For { var, from, to, down, body } => {
                let mut i = self.eval(from, f).int();
                let end = self.eval(to, f).int();
                self.store(var, Value::Int(i), f);
                while if *down { i >= end } else { i <= end } {
                    if self.abort { return Flow::Abort }
                    match self.block(body, f) { Flow::Next | Flow::NextRepeat => {} Flow::ExitRepeat => break, x => return x }
                    i = self.load(var, f).int() + if *down { -1 } else { 1 };
                    self.store(var, Value::Int(i), f);
                }
            }
            Stmt::ForIn(var, l, body) => {
                let items = match self.eval(l, f) { Value::List(l) => l.v.borrow().clone(), Value::Props(l) => l.v.borrow().iter().map(|x| x.1.clone()).collect(), _ => vec![] };
                for v in items {
                    self.store(var, v, f);
                    match self.block(body, f) { Flow::Next | Flow::NextRepeat => {} Flow::ExitRepeat => break, x => return x }
                }
            }
            Stmt::Case(e, arms, other) => {
                let v = self.eval(e, f);
                for (keys, b) in arms {
                    for k in keys { if self.eval(k, f).eq(&v) { return self.block(b, f) } }
                }
                return self.block(other, f);
            }
            Stmt::Tell(b) => return self.block(b, f),
            Stmt::Return(e) => return Flow::Return(e.as_ref().map_or(Value::Void, |e| self.eval(e, f))),
            Stmt::Exit => return Flow::Return(Value::Void),
            Stmt::ExitRepeat => return Flow::ExitRepeat,
            Stmt::NextRepeat => return Flow::NextRepeat,
            Stmt::Global(g) => g.iter().for_each(|g| { f.globals.insert(g.clone(), ()); }),
        }
        Flow::Next
    }

    fn load(&self, n: &Rc<str>, f: &Frame) -> Value {
        if let Some(v) = f.locals.get(n) { return v.clone() }
        if f.globals.contains_key(n) { return self.globals.get(n).cloned().unwrap_or(Value::Void) }
        if let Some(v) = f.me.as_ref().and_then(|o| o.props.borrow().get(&**n).cloned()) { return v }
        Value::Void
    }

    fn store(&mut self, n: &Rc<str>, v: Value, f: &mut Frame) {
        if f.globals.contains_key(n) {
            self.globals.insert(n.clone(), v);
        } else if let (Some(o), true) = (&f.me, f.script.props.contains(n)) {
            o.props.borrow_mut().insert(n.to_string(), v);
        } else {
            f.locals.insert(n.clone(), v);
        }
    }

    fn assign(&mut self, t: &Expr, v: Value, f: &mut Frame) {
        match t {
            Expr::Var(n) => self.store(n, v, f),
            Expr::The(p, of) => { let o = of.as_ref().map(|e| self.eval(e, f)); self.set_the(p, o, v) }
            Expr::Field(..) => self.put(v, Put::Into, t, f),
            _ => self.note(format!("cannot assign to {t:?}")),
        }
    }

    // ---- Text chunks

    fn put(&mut self, v: Value, how: Put, t: &Expr, f: &mut Frame) {
        let new = v.text();
        match t {
            Expr::Chunk(k, a, b, src) => {
                let (a, b) = self.bounds(a, b, f);
                let old = self.eval(src, f).text();
                let r = splice(&old, *k, a, b, |cur| match how { Put::Into => new.clone(), Put::After => format!("{cur}{new}"), Put::Before => format!("{new}{cur}") });
                self.write(src, r, f);
            }
            _ if how == Put::Into => if let Expr::Var(n) = t { self.store(n, v, f) } else { self.write(t, new, f) },
            _ => {
                let old = self.eval(t, f).text();
                self.write(t, if how == Put::After { old + &new } else { new + &old }, f);
            }
        }
    }

    fn write(&mut self, t: &Expr, s: String, f: &mut Frame) {
        match t {
            Expr::Var(n) => self.store(n, Value::Str(s.into()), f),
            Expr::Field(e, l) => {
                let id = self.member_expr(e, l, f);
                let Some(l) = self.lib(id.0).filter(|_| id.1 != 0).cloned() else { self.note(format!("missing field: {e:?}")); return };
                l.file.set_text(l.index, id.1, s);
            }
            Expr::The(..) => self.assign(t, Value::Str(s.into()), f),
            Expr::Chunk(k, a, b, src) => {
                let (a, b) = self.bounds(a, b, f);
                let old = self.eval(src, f).text();
                self.write(src, splice(&old, *k, a, b, |_| s.clone()), f);
            }
            _ => self.note(format!("cannot write to {t:?}")),
        }
    }

    fn bounds(&mut self, a: &Expr, b: &Option<Box<Expr>>, f: &mut Frame) -> (i32, i32) {
        let a = self.eval(a, f).int();
        // in the bytecode a final 0 means "just the first one", so `char 1 to 0` is `char 1`
        (a, b.as_ref().map(|b| self.eval(b, f).int()).filter(|&b| b != 0).unwrap_or(a))
    }

    fn delete(&mut self, t: &Expr, f: &mut Frame) {
        let (k, a, b, src) = match t {
            Expr::Chunk(k, a, b, src) => { let (a, b) = self.bounds(a, b, f); (*k, a, b, src) }
            Expr::Last(k, src) => { let n = count(&self.eval(src, f).text(), *k) as i32; (*k, n, n, src) }
            _ => return self.note(format!("unsupported delete: {t:?}")),
        };
        let c: Vec<char> = self.eval(src, f).text().chars().collect();
        let Some((mut s, mut e)) = range(&c, k, a, b) else { return };
        // deleting an item also removes its separator
        if let Some(d) = delim(k) {
            if c.get(e) == Some(&d) { e += 1 } else if s > 0 && c[s - 1] == d { s -= 1 }
        }
        let r = c[..s].iter().chain(&c[e..]).collect();
        self.write(src, r, f);
    }

    pub(super) fn member_expr(&mut self, e: &Expr, l: &Option<Box<Expr>>, f: &mut Frame) -> MemberId {
        let v = self.eval(e, f);
        let lib = match l { Some(l) => { let l = self.eval(l, f); match self.lib_by(&l) { Some(n) => Some(n), None => return (1, 0) } } None => None };
        self.find_member(&v, lib)
    }

    // ---- Expressions

    pub(super) fn eval(&mut self, e: &Expr, f: &mut Frame) -> Value {
        match e {
            Expr::Void => Value::Void,
            Expr::Int(n) => Value::Int(*n),
            Expr::Float(n) => Value::Float(*n),
            Expr::Str(t) => Value::Str(t.clone()),
            Expr::Sym(t) => Value::Sym(t.clone()),
            Expr::Var(n) => self.load(n, f),
            Expr::List(v) => { let v = v.iter().map(|e| self.eval(e, f)).collect(); Value::list(v) }
            Expr::Props(v) => { let v = v.iter().map(|(k, e)| (self.eval(k, f), self.eval(e, f))).collect(); Value::props(v) }
            Expr::Neg(e) => match self.eval(e, f) { Value::Int(n) => Value::Int(-n), v => Value::Float(-v.float()) },
            Expr::Not(e) => b(!self.eval(e, f).truth()),
            Expr::Bin(op, x, y) => {
                let x = self.eval(x, f);
                // short circuit: the result is the same and useless queries are avoided
                match op {
                    Op::And if !x.truth() => return Value::Int(0),
                    Op::Or if x.truth() => return Value::Int(1),
                    _ => {}
                }
                let y = self.eval(y, f);
                binary(*op, &x, &y)
            }
            Expr::Call(n, args) => self.call_expr(n, args, f),
            Expr::The(p, of) => { let o = of.as_ref().map(|e| self.eval(e, f)); self.get_the(p, o) }
            Expr::Chunk(k, a, b, src) => {
                let (a, b) = self.bounds(a, b, f);
                let c: Vec<char> = self.eval(src, f).text().chars().collect();
                s(&range(&c, *k, a, b).map_or(String::new(), |(x, y)| c[x..y].iter().collect()))
            }
            Expr::Last(k, src) => {
                let c: Vec<char> = self.eval(src, f).text().chars().collect();
                let n = count_chars(&c, *k) as i32;
                s(&range(&c, *k, n, n).map_or(String::new(), |(x, y)| c[x..y].iter().collect()))
            }
            Expr::Count(k, src) => Value::Int(count(&self.eval(src, f).text(), *k) as i32),
            Expr::Sprite(e) => Value::Sprite(self.eval(e, f).int().clamp(0, CHANNELS as i32) as usize),
            Expr::Sound(e) => Value::Sound(self.eval(e, f).int().max(0) as usize),
            Expr::CastLib(e) => { let v = self.eval(e, f); self.lib_by(&v).map_or(Value::Void, Value::CastLib) }
            Expr::Member(e, l) => Value::Member(self.member_expr(e, l, f)),
            Expr::Script(e, l) => Value::Script(self.member_expr(e, l, f)),
            Expr::Field(e, l) => {
                let id = self.member_expr(e, l, f);
                match self.lib(id.0).filter(|_| id.1 != 0) {
                    Some(l) => s(&l.file.text(l.index, id.1).text),
                    None => { self.note(format!("missing field: {e:?}")); s("") }
                }
            }
            Expr::Window(_) => Value::Stage,
        }
    }

    fn call_expr(&mut self, name: &Rc<str>, args: &[Expr], f: &mut Frame) -> Value {
        let mut v: Vec<Value> = args.iter().map(|e| self.eval(e, f)).collect();
        // the bytecode looks for an undeclared variable among the globals if it is the first argument
        if let (Some(Expr::Var(n)), Some(Value::Void)) = (args.first(), v.first()) {
            if !matches!(&**name, "voidp" | "objectp" | "integerp" | "string" | "value" | "integer") {
                if let Some(g) = self.globals.get(n) { v[0] = g.clone() }
            }
        }
        match v.first().cloned() {
            Some(Value::Object(o)) => if let Some(h) = o.script.handler(name).cloned() {
                return self.call(&o.script.clone(), &h, v, Some(o));
            },
            Some(Value::Script(id)) => {
                let Some(s) = self.script_of(id) else { self.note(format!("missing script {id:?} ({})", args.first().map_or(String::new(), |a| format!("{a:?}")))); return Value::Void };
                let o = Rc::new(Object { script: s.clone(), props: Default::default() });
                v[0] = Value::Object(o.clone());
                let Some(h) = s.handler(name).cloned() else { return v[0].clone() };
                return self.call(&s, &h, v, Some(o));
            }
            _ => {}
        }
        // a handler in the same script takes precedence over movie handlers
        if let Some(h) = f.script.handler(name).cloned() { return self.call(&f.script.clone(), &h, v, f.me.clone()) }
        if let Some((s, h)) = self.movie_handler(name) { return self.call(&s, &h, v, None) }
        self.builtin(name, v, f)
    }
}

fn binary(op: Op, x: &Value, y: &Value) -> Value {
    let ints = |x: &Value, y: &Value| match (x, y) {
        (Value::Float(_), _) | (_, Value::Float(_)) => None,
        _ => {
            let i = |v: &Value| match v { Value::Str(t) => t.trim().parse::<i32>().ok(), v => Some(v.int()) };
            Some((i(x)?, i(y)?))
        }
    };
    let num = |fi: fn(i32, i32) -> i32, ff: fn(f64, f64) -> f64| match ints(x, y) {
        Some((a, c)) => Value::Int(fi(a, c)),
        None => Value::Float(ff(x.float(), y.float())),
    };
    if let (Value::List(a), Op::Add | Op::Sub) = (x, op) {
        // arithmetic between a list and a number applies to every element
        return Value::list(a.v.borrow().iter().map(|v| binary(op, v, y)).collect());
    }
    match op {
        // the minesweeper adds 1 to the neighbours of a mine even if they are mines ("*"), which must stay
        Op::Add if matches!((x, y), (Value::Str(t), Value::Int(_)) if !t.trim().is_empty() && x.num().is_none()) => x.clone(),
        Op::Add => num(i32::wrapping_add, |a, c| a + c),
        Op::Sub => num(i32::wrapping_sub, |a, c| a - c),
        Op::Mul => num(i32::wrapping_mul, |a, c| a * c),
        Op::Div => num(|a, c| a.checked_div(c).unwrap_or(0), |a, c| if c == 0.0 { 0.0 } else { a / c }),
        Op::Mod => num(|a, c| a.checked_rem(c).unwrap_or(0), |a, c| a % c),
        Op::Cat => s(&(x.text() + &y.text())),
        Op::CatSp => s(&(x.text() + " " + &y.text())),
        Op::Eq => b(x.eq(y)),
        Op::Ne => b(!x.eq(y)),
        Op::Lt => b(x.order(y) == Ordering::Less),
        Op::Gt => b(x.order(y) == Ordering::Greater),
        Op::Le => b(x.order(y) != Ordering::Greater),
        Op::Ge => b(x.order(y) != Ordering::Less),
        Op::Contains => b(x.text().to_lowercase().contains(&y.text().to_lowercase())),
        Op::Starts => b(x.text().to_lowercase().starts_with(&y.text().to_lowercase())),
        Op::And => b(x.truth() && y.truth()),
        Op::Or => b(x.truth() || y.truth()),
    }
}

fn delim(k: Chunk) -> Option<char> {
    match k { Chunk::Item => Some(','), Chunk::Line => Some('\r'), _ => None }
}

pub(super) fn count(t: &str, k: Chunk) -> usize { count_chars(&t.chars().collect::<Vec<_>>(), k) }

fn count_chars(c: &[char], k: Chunk) -> usize {
    match k {
        Chunk::Char => c.len(),
        Chunk::Word => words(c).len(),
        _ if c.is_empty() => 0,
        _ => 1 + c.iter().filter(|x| **x == delim(k).unwrap()).count(),
    }
}

fn words(c: &[char]) -> Vec<(usize, usize)> {
    let (mut v, mut start) = (vec![], None);
    for i in 0..=c.len() {
        match (start, c.get(i).is_some_and(|x| !x.is_whitespace())) {
            (None, true) => start = Some(i),
            (Some(s), false) => { v.push((s, i)); start = None }
            _ => {}
        }
    }
    v
}

/// Character range of the chunks `a..=b` (from 1).
fn range(c: &[char], k: Chunk, a: i32, b: i32) -> Option<(usize, usize)> {
    if b < a || b < 1 { return None }
    let (a, b) = (a.max(1) as usize - 1, b as usize - 1);
    if k == Chunk::Char { return (a < c.len()).then(|| (a, (b + 1).min(c.len()))) }
    let parts = match delim(k) {
        None => words(c),
        Some(d) => {
            let (mut v, mut start) = (vec![], 0);
            for i in 0..=c.len() { if i == c.len() || c[i] == d { v.push((start, i)); start = i + 1 } }
            v
        }
    };
    Some((parts.get(a)?.0, parts.get(b).or(parts.last())?.1))
}

/// Replaces a chunk, adding separators if the string is too short.
fn splice(old: &str, k: Chunk, a: i32, b: i32, f: impl Fn(&str) -> String) -> String {
    let mut c: Vec<char> = old.chars().collect();
    if let Some(d) = delim(k) { while (count_chars(&c, k).max(1) as i32) < a { c.push(d) } }
    let (s, e) = range(&c, k, a, b).unwrap_or((c.len(), c.len()));
    let cur: String = c[s..e].iter().collect();
    c[..s].iter().collect::<String>() + &f(&cur) + &c[e..].iter().collect::<String>()
}
