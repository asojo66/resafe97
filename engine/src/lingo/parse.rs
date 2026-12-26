//! Lingo parser (Director 5 dialect, as written by ProjectorRays).
use super::value::MemberId;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chunk { Char, Word, Item, Line }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op { Add, Sub, Mul, Div, Mod, Cat, CatSp, Eq, Ne, Lt, Gt, Le, Ge, Contains, Starts, And, Or }

#[derive(Clone, Debug)]
pub enum Expr {
    Void,
    Int(i32),
    Float(f64),
    Str(Rc<str>),
    Sym(Rc<str>),
    Var(Rc<str>),
    List(Vec<Expr>),
    Props(Vec<(Expr, Expr)>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Call(Rc<str>, Vec<Expr>),
    /// `the X`, `the X of Y`
    The(Rc<str>, Option<Box<Expr>>),
    Chunk(Chunk, Box<Expr>, Option<Box<Expr>>, Box<Expr>),
    Last(Chunk, Box<Expr>),
    Count(Chunk, Box<Expr>),
    Sprite(Box<Expr>),
    Sound(Box<Expr>),
    CastLib(Box<Expr>),
    Member(Box<Expr>, Option<Box<Expr>>),
    Field(Box<Expr>, Option<Box<Expr>>),
    Script(Box<Expr>, Option<Box<Expr>>),
    Window(Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Put { Into, After, Before }

#[derive(Clone, Debug)]
pub enum Stmt {
    Expr(Expr),
    Set(Expr, Expr),
    Put(Expr, Put, Expr),
    Print(Expr),
    Delete(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For { var: Rc<str>, from: Expr, to: Expr, down: bool, body: Vec<Stmt> },
    ForIn(Rc<str>, Expr, Vec<Stmt>),
    Case(Expr, Vec<(Vec<Expr>, Vec<Stmt>)>, Vec<Stmt>),
    Tell(Vec<Stmt>),
    Return(Option<Expr>),
    Exit,
    ExitRepeat,
    NextRepeat,
    Global(Vec<Rc<str>>),
}

#[derive(Debug, Default)]
pub struct Handler {
    pub name: String,
    pub params: Vec<Rc<str>>,
    pub globals: Vec<Rc<str>>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Default)]
pub struct Script {
    pub id: MemberId,
    pub name: String,
    /// Movie script: its handlers are visible from everywhere.
    pub movie: bool,
    pub props: Vec<Rc<str>>,
    pub globals: Vec<Rc<str>>,
    pub handlers: Vec<Rc<Handler>>,
}

impl Script {
    pub fn handler(&self, name: &str) -> Option<&Rc<Handler>> {
        self.handlers.iter().find(|h| h.name.eq_ignore_ascii_case(name))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Int(i32),
    Float(f64),
    Str(String),
    Sym(String),
    Id(String),
    Op(&'static str),
    Nl,
    Eof,
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    const OPS: [&str; 19] = ["<>", "<=", ">=", "&&", "(", ")", "[", "]", ",", ":", "+", "-", "*", "/", "&", "=", "<", ">", "."];
    let c: Vec<char> = src.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    let word = |c: char| c.is_alphanumeric() || c == '_';
    'next: while i < c.len() {
        let ch = c[i];
        let start = i;
        if ch == '\n' || ch == '\r' {
            if out.last() != Some(&Tok::Nl) { out.push(Tok::Nl) }
            i += 1;
        } else if ch.is_whitespace() {
            i += 1;
        } else if ch == '-' && c.get(i + 1) == Some(&'-') {
            while i < c.len() && c[i] != '\n' && c[i] != '\r' { i += 1 }
        } else if ch == '"' {
            i += 1;
            while i < c.len() && c[i] != '"' { i += 1 }
            out.push(Tok::Str(c[start + 1..i].iter().collect()));
            i += 1;
        } else if ch == '#' {
            i += 1;
            while i < c.len() && word(c[i]) { i += 1 }
            out.push(Tok::Sym(c[start + 1..i].iter().collect()));
        } else if ch.is_ascii_digit() || ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') { i += 1 }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') && c.get(i + 1).is_some_and(|d| d.is_ascii_digit() || *d == '-' || *d == '+') {
                i += 2;
                while i < c.len() && c[i].is_ascii_digit() { i += 1 }
            }
            let t: String = c[start..i].iter().collect();
            out.push(match t.parse::<i32>() {
                Ok(n) => Tok::Int(n),
                _ => Tok::Float(t.parse().map_err(|_| format!("invalid number: {t}"))?),
            });
        } else if word(ch) {
            while i < c.len() && word(c[i]) { i += 1 }
            out.push(Tok::Id(c[start..i].iter().collect()));
        } else {
            for op in OPS {
                if c[i..].starts_with(&op.chars().collect::<Vec<_>>()) {
                    out.push(Tok::Op(op));
                    i += op.len();
                    continue 'next;
                }
            }
            return Err(format!("unexpected character {ch:?}"));
        }
    }
    out.push(Tok::Nl);
    out.push(Tok::Eof);
    Ok(out)
}

struct P {
    t: Vec<Tok>,
    i: usize,
}

type R<T> = Result<T, String>;

pub fn script(src: &str, id: MemberId, name: &str) -> R<Script> {
    let mut p = P { t: lex(src)?, i: 0 };
    let mut s = Script { id, name: name.into(), ..Default::default() };
    loop {
        p.skip_nl();
        if p.peek() == &Tok::Eof { return Ok(s) }
        if p.take("on") {
            s.handlers.push(Rc::new(p.handler()?));
        } else if p.take("global") {
            s.globals.extend(p.names()?);
        } else if p.take("property") {
            s.props.extend(p.names()?);
        } else if p.take("factory") {
            return Ok(s); // there is only one debugging factory, and it is unused
        } else {
            return Err(p.oops("expected \"on\""));
        }
    }
}

/// Text of a `do`: one or more statements.
pub fn statements(src: &str) -> R<Vec<Stmt>> {
    let mut p = P { t: lex(src)?, i: 0 };
    let v = p.block(&[])?;
    if p.peek() == &Tok::Eof { Ok(v) } else { Err(p.oops("trailing text")) }
}

/// Text of a `value`: one expression.
pub fn expression(src: &str) -> R<Expr> {
    let mut p = P { t: lex(src)?, i: 0 };
    p.skip_nl();
    let e = p.expr()?;
    p.skip_nl();
    if p.peek() == &Tok::Eof { Ok(e) } else { Err(p.oops("trailing text")) }
}

/// Global properties: an `of` that follows belongs to the outer expression.
const GLOBAL_ONLY: [&str; 18] = ["mouseline", "clickon", "mouseh", "mousev", "ticks", "frame", "stage", "key", "keycode", "mousedown",
    "stilldown", "moviename", "moviepath", "framelabel", "soundlevel", "mouseword", "mousechar", "mouseitem"];

impl P {
    fn peek(&self) -> &Tok { &self.t[self.i.min(self.t.len() - 1)] }
    fn at(&self, k: usize) -> &Tok { &self.t[(self.i + k).min(self.t.len() - 1)] }
    fn next(&mut self) -> Tok { let t = self.peek().clone(); self.i += 1; t }
    fn oops(&self, m: &str) -> String {
        let a = self.i.saturating_sub(6);
        format!("{m}, at {:?}", &self.t[a..(self.i + 3).min(self.t.len())])
    }
    fn is(&self, w: &str) -> bool { matches!(self.peek(), Tok::Id(x) if x.eq_ignore_ascii_case(w)) }
    fn take(&mut self, w: &str) -> bool { let y = self.is(w); self.i += y as usize; y }
    fn op(&mut self, o: &str) -> bool { let y = matches!(self.peek(), Tok::Op(x) if *x == o); self.i += y as usize; y }
    fn need(&mut self, w: &str) -> R<()> { if self.take(w) || self.op(w) { Ok(()) } else { Err(self.oops(&format!("expected \"{w}\""))) } }
    fn skip_nl(&mut self) { while self.peek() == &Tok::Nl { self.i += 1 } }
    fn eol(&mut self) -> R<()> {
        match self.peek() { Tok::Nl => { self.skip_nl(); Ok(()) } Tok::Eof => Ok(()), _ => Err(self.oops("expected end of line")) }
    }
    fn ident(&mut self) -> R<String> {
        match self.next() { Tok::Id(s) => Ok(s), _ => { self.i -= 1; Err(self.oops("expected a name")) } }
    }
    fn names(&mut self) -> R<Vec<Rc<str>>> {
        let mut v = vec![];
        while let Tok::Id(_) = self.peek() {
            v.push(self.ident()?.to_ascii_lowercase().into());
            self.op(",");
        }
        Ok(v)
    }

    fn handler(&mut self) -> R<Handler> {
        let name = self.ident()?;
        let params = self.names()?;
        let mut body = self.block(&["end"]).map_err(|e| format!("{name}: {e}"))?;
        self.need("end")?;
        let mut globals = vec![];
        body.retain(|s| if let Stmt::Global(g) = s { globals.extend(g.iter().cloned()); false } else { true });
        Ok(Handler { name, params, globals, body })
    }

    /// Statements up to one of the closing words (which is not consumed).
    fn block(&mut self, stop: &[&str]) -> R<Vec<Stmt>> {
        let mut v = vec![];
        loop {
            self.skip_nl();
            if self.peek() == &Tok::Eof { return if stop.is_empty() { Ok(v) } else { Err(self.oops("missing \"end\"")) } }
            if stop.iter().any(|w| self.is(w)) { return Ok(v) }
            v.push(self.stmt()?);
        }
    }

    fn stmt(&mut self) -> R<Stmt> {
        let word = match self.peek() { Tok::Id(w) => w.to_ascii_lowercase(), _ => return Err(self.oops("unrecognised statement")) };
        let call = matches!(self.at(1), Tok::Op("("));
        let s = match word.as_str() {
            "set" => {
                self.i += 1;
                let t = self.primary()?;
                if !self.take("to") { self.need("=")? }
                Stmt::Set(t, self.expr()?)
            }
            "put" if !call || !matches!(self.at(2), Tok::Op(")")) => {
                self.i += 1;
                let e = self.expr()?;
                let how = if self.take("into") { Put::Into } else if self.take("after") { Put::After } else if self.take("before") { Put::Before } else {
                    while self.op(",") { self.expr()?; }
                    self.eol()?;
                    return Ok(Stmt::Print(e));
                };
                Stmt::Put(e, how, self.primary()?)
            }
            "delete" => { self.i += 1; Stmt::Delete(self.primary()?) }
            "global" => { self.i += 1; Stmt::Global(self.names()?) }
            "return" => { self.i += 1; Stmt::Return(if self.peek() == &Tok::Nl { None } else { Some(self.expr()?) }) }
            "exit" => { self.i += 1; if self.take("repeat") { Stmt::ExitRepeat } else { Stmt::Exit } }
            "next" => { self.i += 1; self.need("repeat")?; Stmt::NextRepeat }
            "if" => { self.i += 1; return self.if_() }
            "repeat" => { self.i += 1; self.repeat()? }
            "case" => { self.i += 1; self.case()? }
            "tell" => {
                self.i += 1;
                self.primary()?;
                self.eol()?;
                let b = self.block(&["end"])?;
                self.need("end")?;
                self.need("tell")?;
                Stmt::Tell(b)
            }
            // "sound stop 1", "sound playFile 2, path"
            "sound" if !call => {
                self.i += 1;
                let what = self.ident()?.to_ascii_lowercase();
                Stmt::Expr(Expr::Call(format!("sound {what}").into(), self.args_bare()?))
            }
            _ => match (self.at(1).clone(), word.as_str()) {
                // command without parentheses: "PanoFrameScript 1", "nothing"
                (Tok::Nl | Tok::Eof, _) => { self.i += 1; Stmt::Expr(Expr::Call(word.into(), vec![])) }
                (Tok::Int(_) | Tok::Str(_) | Tok::Id(_) | Tok::Sym(_) | Tok::Float(_), w) if !["the", "member", "char", "word", "item", "line"].contains(&w) => {
                    self.i += 1;
                    Stmt::Expr(Expr::Call(word.into(), self.args_bare()?))
                }
                _ => Stmt::Expr(self.expr()?),
            },
        };
        self.eol()?;
        Ok(s)
    }

    fn args_bare(&mut self) -> R<Vec<Expr>> {
        let mut v = vec![];
        while !matches!(self.peek(), Tok::Nl | Tok::Eof) {
            v.push(self.expr()?);
            if !self.op(",") { break }
        }
        Ok(v)
    }

    fn if_(&mut self) -> R<Stmt> {
        let c = self.expr()?;
        self.need("then")?;
        if self.peek() != &Tok::Nl {
            let a = vec![self.stmt()?];
            let b = if self.take("else") { vec![self.stmt()?] } else { vec![] };
            return Ok(Stmt::If(c, a, b));
        }
        let a = self.block(&["else", "end"])?;
        if self.take("else") {
            if self.take("if") { return Ok(Stmt::If(c, a, vec![self.if_()?])) }
            let b = self.block(&["end"])?;
            self.need("end")?;
            self.need("if")?;
            self.eol()?;
            return Ok(Stmt::If(c, a, b));
        }
        self.need("end")?;
        self.need("if")?;
        self.eol()?;
        Ok(Stmt::If(c, a, vec![]))
    }

    fn repeat(&mut self) -> R<Stmt> {
        let body = |p: &mut P| -> R<Vec<Stmt>> {
            p.eol()?;
            let b = p.block(&["end"])?;
            p.need("end")?;
            p.need("repeat")?;
            Ok(b)
        };
        if self.take("while") {
            let c = self.expr()?;
            return Ok(Stmt::While(c, body(self)?));
        }
        self.need("with")?;
        let var: Rc<str> = self.ident()?.to_ascii_lowercase().into();
        if self.take("in") {
            let l = self.expr()?;
            return Ok(Stmt::ForIn(var, l, body(self)?));
        }
        self.need("=")?;
        let from = self.expr()?;
        let down = self.take("down");
        self.need("to")?;
        let to = self.expr()?;
        Ok(Stmt::For { var, from, to, down, body: body(self)? })
    }

    fn case(&mut self) -> R<Stmt> {
        let e = self.expr()?;
        self.need("of")?;
        let (mut arms, mut other) = (vec![], vec![]);
        loop {
            self.skip_nl();
            if self.take("end") { self.need("case")?; return Ok(Stmt::Case(e, arms, other)) }
            if self.take("otherwise") {
                self.op(":");
                other = self.block(&["end"])?;
                continue;
            }
            let mut keys = vec![self.expr()?];
            while self.op(",") { keys.push(self.expr()?) }
            self.need(":")?;
            // the body ends where another label begins (a line ending in ":")
            let mut b = vec![];
            loop {
                self.skip_nl();
                if self.is("end") || self.is("otherwise") || self.label_ahead() { break }
                b.push(self.stmt()?);
            }
            arms.push((keys, b));
        }
    }

    fn label_ahead(&self) -> bool {
        let (mut k, mut depth) = (0, 0);
        loop {
            match self.at(k) {
                Tok::Nl | Tok::Eof => return false,
                Tok::Op("[" | "(") => depth += 1,
                Tok::Op("]" | ")") => depth -= 1,
                Tok::Op(":") if depth == 0 => return true,
                _ => {}
            }
            k += 1;
        }
    }

    pub fn expr(&mut self) -> R<Expr> { self.binary(0) }

    fn binary(&mut self, level: usize) -> R<Expr> {
        const LEVELS: [&[(&str, Op)]; 5] = [
            &[("and", Op::And), ("or", Op::Or)],
            &[("=", Op::Eq), ("<>", Op::Ne), ("<=", Op::Le), (">=", Op::Ge), ("<", Op::Lt), (">", Op::Gt), ("contains", Op::Contains), ("starts", Op::Starts)],
            &[("&&", Op::CatSp), ("&", Op::Cat)],
            &[("+", Op::Add), ("-", Op::Sub)],
            &[("*", Op::Mul), ("/", Op::Div), ("mod", Op::Mod)],
        ];
        if level == LEVELS.len() { return self.unary() }
        let mut a = self.binary(level + 1)?;
        'more: loop {
            for (w, op) in LEVELS[level] {
                if self.take(w) || self.op(w) {
                    a = Expr::Bin(*op, Box::new(a), Box::new(self.binary(level + 1)?));
                    continue 'more;
                }
            }
            return Ok(a);
        }
    }

    fn unary(&mut self) -> R<Expr> {
        if self.op("-") {
            return Ok(match self.unary()? { Expr::Int(n) => Expr::Int(-n), Expr::Float(f) => Expr::Float(-f), e => Expr::Neg(Box::new(e)) });
        }
        if self.take("not") { return Ok(Expr::Not(Box::new(self.unary()?))) }
        self.primary()
    }

    /// Can the token after the current one start an operand?
    fn operand_follows(&self) -> bool {
        match self.at(1) {
            Tok::Id(w) => !["of", "to", "then", "and", "or", "mod", "contains", "starts", "in", "into", "after", "before"].contains(&w.to_ascii_lowercase().as_str()),
            Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Op("(") => true,
            Tok::Op("-") => matches!(self.at(2), Tok::Int(30000)), // "char -30000" = the last one
            _ => false,
        }
    }

    fn args(&mut self) -> R<Vec<Expr>> {
        let mut v = vec![];
        self.need("(")?;
        while !self.op(")") {
            v.push(self.expr()?);
            if !self.op(",") { self.need(")")?; break }
        }
        Ok(v)
    }

    fn of_lib(&mut self) -> R<Option<Box<Expr>>> {
        if self.is("of") && matches!(self.at(1), Tok::Id(w) if w.eq_ignore_ascii_case("castlib")) {
            self.i += 2;
            return Ok(Some(Box::new(self.primary()?)));
        }
        Ok(None)
    }

    fn chunk_kind(w: &str) -> Option<Chunk> {
        Some(match w { "char" | "chars" => Chunk::Char, "word" | "words" => Chunk::Word, "item" | "items" => Chunk::Item, "line" | "lines" => Chunk::Line, _ => return None })
    }

    fn primary(&mut self) -> R<Expr> {
        let word = match self.peek().clone() {
            Tok::Int(n) => { self.i += 1; return Ok(Expr::Int(n)) }
            Tok::Float(f) => { self.i += 1; return Ok(Expr::Float(f)) }
            Tok::Str(s) => { self.i += 1; return Ok(Expr::Str(s.into())) }
            Tok::Sym(s) => { self.i += 1; return Ok(Expr::Sym(s.into())) }
            Tok::Op("-") => return self.unary(),
            Tok::Op("(") => { self.i += 1; let e = self.expr()?; self.need(")")?; return Ok(e) }
            Tok::Op("[") => { self.i += 1; return self.list() }
            Tok::Id(w) => w.to_ascii_lowercase(),
            _ => return Err(self.oops("expected an expression")),
        };
        if word == "the" { self.i += 1; return self.the() }
        if word == "not" { return self.unary() }
        if self.operand_follows() {
            if let Some(k) = Self::chunk_kind(&word) {
                self.i += 1;
                let a = Box::new(self.expr()?);
                let b = if self.take("to") { Some(Box::new(self.expr()?)) } else { None };
                self.need("of")?;
                let src = Box::new(self.primary()?);
                if matches!(*a, Expr::Int(-30000)) { return Ok(Expr::Last(k, src)) }
                return Ok(Expr::Chunk(k, a, b, src));
            }
            let kind = ["sprite", "sound", "castlib", "member", "cast", "field", "script", "window"].iter().find(|k| **k == word);
            if let Some(kind) = kind {
                self.i += 1;
                if (*kind == "field" || *kind == "member") && (self.is("member") || self.is("field")) && self.operand_follows() {
                    // "field member "x""
                    let e = Box::new(self.primary()?);
                    return Ok(if *kind == "field" { Expr::Field(e, None) } else { Expr::Member(e, None) });
                }
                let e = Box::new(self.primary()?);
                return Ok(match *kind {
                    "sprite" => Expr::Sprite(e),
                    "sound" => Expr::Sound(e),
                    "castlib" => Expr::CastLib(e),
                    "window" => Expr::Window(e),
                    "field" => Expr::Field(e, self.of_lib()?),
                    "script" => Expr::Script(e, self.of_lib()?),
                    _ => Expr::Member(e, self.of_lib()?),
                });
            }
        }
        self.i += 1;
        if matches!(self.peek(), Tok::Op("(")) {
            return Ok(Expr::Call(word.into(), self.args()?));
        }
        Ok(match word.as_str() {
            "empty" => Expr::Str("".into()),
            "return" => Expr::Str("\r".into()),
            "quote" => Expr::Str("\"".into()),
            "tab" => Expr::Str("\t".into()),
            "space" => Expr::Str(" ".into()),
            "enter" => Expr::Str("\u{3}".into()),
            "backspace" => Expr::Str("\u{8}".into()),
            "true" => Expr::Int(1),
            "false" => Expr::Int(0),
            "void" => Expr::Void,
            "pi" => Expr::Float(std::f64::consts::PI),
            _ => Expr::Var(word.into()),
        })
    }

    fn list(&mut self) -> R<Expr> {
        if self.op(":") { self.need("]")?; return Ok(Expr::Props(vec![])) }
        if self.op("]") { return Ok(Expr::List(vec![])) }
        let first = self.expr()?;
        if self.op(":") {
            let mut v = vec![(first, self.expr()?)];
            while self.op(",") {
                let k = self.expr()?;
                self.need(":")?;
                v.push((k, self.expr()?));
            }
            self.need("]")?;
            return Ok(Expr::Props(v));
        }
        let mut v = vec![first];
        while self.op(",") { v.push(self.expr()?) }
        self.need("]")?;
        Ok(Expr::List(v))
    }

    fn the(&mut self) -> R<Expr> {
        let mut name = self.ident()?.to_ascii_lowercase();
        if name == "last" {
            let k = Self::chunk_kind(&self.ident()?.to_ascii_lowercase()).ok_or_else(|| self.oops("chunk"))?;
            if !self.take("in") { self.need("of")? }
            return Ok(Expr::Last(k, Box::new(self.primary()?)));
        }
        if ["long", "short", "abbr", "abbrev", "abbreviated"].contains(&name.as_str()) {
            name = format!("{name} {}", self.ident()?.to_ascii_lowercase());
            return Ok(Expr::The(name.into(), None));
        }
        if !self.is("of") || GLOBAL_ONLY.contains(&name.as_str()) { return Ok(Expr::The(name.into(), None)) }
        self.i += 1;
        if name == "number" {
            if let Tok::Id(w) = self.peek().clone() {
                let w = w.to_ascii_lowercase();
                if w.ends_with('s') {
                    if let Some(k) = Self::chunk_kind(&w) {
                        self.i += 1;
                        if !self.take("in") { self.need("of")? }
                        return Ok(Expr::Count(k, Box::new(self.primary()?)));
                    }
                    if ["castlibs", "xtras", "castmembers", "members", "menus"].contains(&w.as_str()) {
                        self.i += 1;
                        let of = if self.take("of") { Some(Box::new(self.primary()?)) } else { None };
                        return Ok(Expr::The(format!("number of {w}").into(), of));
                    }
                }
            }
        }
        Ok(Expr::The(name.into(), Some(Box::new(self.primary()?))))
    }
}
