//! Texture expressions: a small formula language evaluated per surface sample, so any texture can
//! be written as a few lines instead of picking a preset.
//!
//! A program is statements separated by `;` or new lines, each `name = expr`. Every sample runs
//! the whole program with the inputs `p` (model-space point), `n` (smooth normal), `x y z`
//! (components of `p`), `curv` (signed curvature) and `seed`. The outputs `color` (sRGB 0..1),
//! `rough`, `metal`, `height` (model units, drives bump) and `glow` (emissive) are read after the
//! last statement; an output the program never assigns keeps the texture's own value.
//!
//! [`compile`] parses and resolves names once; [`Program::eval`] walks the resulting tree per
//! sample with a reused slot buffer, so nothing is parsed or allocated per pixel.

use std::cell::RefCell;
use std::f64::consts::{PI, TAU};

use crate::math::Vec3;
use crate::texture::{value_noise, worley};

/// Longest argument list a call may have (also the size of the argument buffer).
const MAX_ARGS: usize = 16;
/// Input names, in slot order: `p n x y z curv seed`.
const INPUTS: [&str; 7] = ["p", "n", "x", "y", "z", "curv", "seed"];
/// Output names, in the order of [`Program::outs`].
const OUTPUTS: [&str; 5] = ["color", "rough", "metal", "height", "glow"];
const FIRST_VAR_SLOT: usize = INPUTS.len();

/// Every function name, for "did you mean" hints.
const NAMES: &[&str] = &[
    "noise", "fbm", "ridged", "turb", "cells", "cells2", "cellid", "warp", "mix", "smoothstep", "step", "clamp", "abs", "sin",
    "cos", "tan", "fract", "floor", "sqrt", "pow", "min", "max", "length", "dot", "normalize", "rgb", "vec3", "hsv", "hex",
    "ramp", "stripes", "checker", "hexgrid", "bricks", "hexgrid3", "bricks3", "angle", "radius",
];

/// A value: a scalar, or a colour / vector triple.
#[derive(Clone, Copy, Debug)]
enum V {
    S(f64),
    C([f64; 3]),
}

/// Outputs of one evaluation. `None` means the program did not assign that output.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExprOut {
    pub color: Option<[f32; 3]>,
    pub rough: Option<f32>,
    pub metal: Option<f32>,
    pub height: Option<f64>,
    pub glow: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Gt,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Func {
    Noise,
    Fbm,
    Ridged,
    Turb,
    Cells,
    Cells2,
    CellId,
    Warp,
    Mix,
    Smoothstep,
    Step,
    Clamp,
    Abs,
    Sin,
    Cos,
    Tan,
    Fract,
    Floor,
    Sqrt,
    Pow,
    Min,
    Max,
    Length,
    Dot,
    Normalize,
    Rgb,
    Hsv,
    Ramp,
    Stripes,
    Checker,
    HexGrid,
    Bricks,
    HexGrid3,
    Bricks3,
    Angle,
    Radius,
}

/// Compiled expression tree. Slots index the evaluation buffer; inputs occupy the first slots.
#[derive(Debug)]
enum Node {
    Const(V),
    Slot(usize),
    Neg(Box<Node>),
    Bin(Op, Box<Node>, Box<Node>),
    Member(Box<Node>, usize),
    Call(Func, Vec<Node>),
}

/// A compiled texture expression. Cheap to evaluate, immutable, shareable across threads.
#[derive(Debug)]
pub struct Program {
    src: String,
    stmts: Vec<(usize, Node)>,
    nslots: usize,
    /// Slot of each output in [`OUTPUTS`] order, when the program assigns it.
    outs: [Option<usize>; 5],
}

thread_local! {
    static SLOTS: RefCell<Vec<V>> = const { RefCell::new(Vec::new()) };
}

impl Program {
    pub fn source(&self) -> &str {
        &self.src
    }

    /// True when the program assigns `glow`, so a bake needs an emissive map.
    pub fn writes_glow(&self) -> bool {
        self.outs[4].is_some()
    }

    /// True when the program assigns `height`, so its surface gets relief.
    pub fn writes_height(&self) -> bool {
        self.outs[3].is_some()
    }

    /// Runs the program at a model-space point `p` with normal `n`.
    pub fn eval(&self, p: Vec3, n: Vec3, curv: f64, seed: u64) -> ExprOut {
        SLOTS.with(|cell| {
            let mut s = cell.borrow_mut();
            s.clear();
            s.resize(self.nslots, V::S(0.0));
            s[0] = V::C([p.x, p.y, p.z]);
            s[1] = V::C([n.x, n.y, n.z]);
            s[2] = V::S(p.x);
            s[3] = V::S(p.y);
            s[4] = V::S(p.z);
            s[5] = V::S(curv);
            s[6] = V::S(seed as f64);
            for (slot, node) in &self.stmts {
                let v = eval(node, &s[..], seed);
                s[*slot] = v;
            }
            let get = |k: usize| self.outs[k].map(|slot| s[slot]);
            ExprOut {
                color: get(0).map(|v| arr(v).map(|c| c.clamp(0.0, 1.0) as f32)),
                rough: get(1).map(|v| scalar(v).clamp(0.0, 1.0) as f32),
                metal: get(2).map(|v| scalar(v).clamp(0.0, 1.0) as f32),
                height: get(3).map(scalar),
                glow: get(4).map(|v| arr(v).map(|c| c.max(0.0) as f32)),
            }
        })
    }
}

/// Parses and checks a program. Errors name the column (and line, for multi-line programs).
pub fn compile(src: &str) -> Result<Program, String> {
    let chars: Vec<char> = src.chars().collect();
    let toks = lex(&chars)?;
    let mut p = Parser { chars, toks, i: 0, vars: Vec::new(), stmts: Vec::new(), outs: [None; 5] };
    p.program()?;
    if p.stmts.is_empty() {
        return Err("texture expr: empty expression, write e.g. \"color = rgb(0.8, 0.2, 0.1)\"".into());
    }
    if p.outs.iter().all(Option::is_none) {
        return Err(format!("texture expr: no output set, assign at least one of {}", OUTPUTS.join(", ")));
    }
    Ok(Program { src: src.to_string(), stmts: p.stmts, nslots: FIRST_VAR_SLOT + p.vars.len(), outs: p.outs })
}

// ---------------------------------------------------------------------------------------------
// Lexer

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Str(String),
    Sym(char),
    Sep,
    Eof,
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    pos: usize,
}

/// Formats an error with the position of `pos` in the source.
fn report(chars: &[char], pos: usize, msg: &str, hint: Option<&str>) -> String {
    let pos = pos.min(chars.len());
    let before = &chars[..pos];
    let line = before.iter().filter(|&&c| c == '\n').count() + 1;
    let line_start = before.iter().rposition(|&c| c == '\n').map_or(0, |k| k + 1);
    let col = pos - line_start + 1;
    let at = if line == 1 { format!("column {col}") } else { format!("line {line}, column {col}") };
    let hint = hint.map_or(String::new(), |h| format!(" (did you mean '{h}'?)"));
    format!("texture expr: {msg} at {at}{hint}")
}

fn lex(chars: &[char]) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' || c == ';' {
            out.push(Token { tok: Tok::Sep, pos: i });
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            let v = text.parse::<f64>().map_err(|_| report(chars, start, &format!("bad number '{text}'"), None))?;
            out.push(Token { tok: Tok::Num(v), pos: start });
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(Token { tok: Tok::Ident(chars[start..i].iter().collect()), pos: start });
        } else if c == '"' || c == '\'' {
            let start = i;
            i += 1;
            let body = i;
            while i < chars.len() && chars[i] != c {
                i += 1;
            }
            if i >= chars.len() {
                return Err(report(chars, start, "unterminated text in quotes", None));
            }
            out.push(Token { tok: Tok::Str(chars[body..i].iter().collect()), pos: start });
            i += 1;
        } else if "+-*/(),.=<>".contains(c) {
            out.push(Token { tok: Tok::Sym(c), pos: i });
            i += 1;
        } else {
            return Err(report(chars, i, &format!("unexpected character '{c}'"), None));
        }
    }
    out.push(Token { tok: Tok::Eof, pos: chars.len() });
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Parser: builds the tree while resolving names, so errors come out in source order.

struct Parser {
    chars: Vec<char>,
    toks: Vec<Token>,
    i: usize,
    /// User variables; variable `k` lives in slot `FIRST_VAR_SLOT + k`.
    vars: Vec<String>,
    stmts: Vec<(usize, Node)>,
    outs: [Option<usize>; 5],
}

impl Parser {
    fn tok(&self) -> &Tok {
        &self.toks[self.i].tok
    }

    fn pos(&self) -> usize {
        self.toks[self.i].pos
    }

    fn tok_at(&self, ahead: usize) -> &Tok {
        &self.toks[(self.i + ahead).min(self.toks.len() - 1)].tok
    }

    fn advance(&mut self) -> Tok {
        let t = self.toks[self.i].tok.clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }

    fn fail<T>(&self, pos: usize, msg: impl AsRef<str>, hint: Option<String>) -> Result<T, String> {
        Err(report(&self.chars, pos, msg.as_ref(), hint.as_deref()))
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if *self.tok() == Tok::Sym(c) {
            self.advance();
            Ok(())
        } else {
            self.fail(self.pos(), format!("expected '{c}'"), None)
        }
    }

    fn program(&mut self) -> Result<(), String> {
        loop {
            while *self.tok() == Tok::Sep {
                self.advance();
            }
            if *self.tok() == Tok::Eof {
                return Ok(());
            }
            self.statement()?;
            match self.tok() {
                Tok::Sep | Tok::Eof => {}
                _ => return self.fail(self.pos(), "expected ';' or a new line after the statement", None),
            }
        }
    }

    fn statement(&mut self) -> Result<(), String> {
        let pos = self.pos();
        let name = match self.tok().clone() {
            Tok::Ident(n) => n,
            _ => {
                return self.fail(pos, "expected 'name = expression', e.g. color = rgb(0.8, 0.2, 0.1)", None);
            }
        };
        if *self.tok_at(1) != Tok::Sym('=') {
            return self.fail(pos, format!("expected '=' after '{name}'"), None);
        }
        if INPUTS.contains(&name.as_str()) || name == "pi" {
            return self.fail(pos, format!("'{name}' is a built-in input and cannot be assigned"), None);
        }
        self.advance();
        self.advance();
        let node = self.expr()?;
        let slot = match self.vars.iter().position(|v| *v == name) {
            Some(k) => FIRST_VAR_SLOT + k,
            None => {
                self.vars.push(name.clone());
                FIRST_VAR_SLOT + self.vars.len() - 1
            }
        };
        if let Some(k) = OUTPUTS.iter().position(|&o| o == name) {
            self.outs[k] = Some(slot);
        }
        self.stmts.push((slot, node));
        Ok(())
    }

    fn expr(&mut self) -> Result<Node, String> {
        let mut lhs = self.sum()?;
        loop {
            let op = match self.tok() {
                Tok::Sym('<') => Op::Lt,
                Tok::Sym('>') => Op::Gt,
                _ => return Ok(lhs),
            };
            self.advance();
            let rhs = self.sum()?;
            lhs = Node::Bin(op, Box::new(lhs), Box::new(rhs));
        }
    }

    fn sum(&mut self) -> Result<Node, String> {
        let mut lhs = self.product()?;
        loop {
            let op = match self.tok() {
                Tok::Sym('+') => Op::Add,
                Tok::Sym('-') => Op::Sub,
                _ => return Ok(lhs),
            };
            self.advance();
            let rhs = self.product()?;
            lhs = Node::Bin(op, Box::new(lhs), Box::new(rhs));
        }
    }

    fn product(&mut self) -> Result<Node, String> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.tok() {
                Tok::Sym('*') => Op::Mul,
                Tok::Sym('/') => Op::Div,
                _ => return Ok(lhs),
            };
            self.advance();
            let rhs = self.unary()?;
            lhs = Node::Bin(op, Box::new(lhs), Box::new(rhs));
        }
    }

    fn unary(&mut self) -> Result<Node, String> {
        match self.tok() {
            Tok::Sym('-') => {
                self.advance();
                Ok(Node::Neg(Box::new(self.unary()?)))
            }
            Tok::Sym('+') => {
                self.advance();
                self.unary()
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Result<Node, String> {
        let mut node = self.primary()?;
        while *self.tok() == Tok::Sym('.') {
            self.advance();
            let pos = self.pos();
            let k = match self.tok() {
                Tok::Ident(s) => match s.as_str() {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    _ => return self.fail(pos, "expected .x, .y or .z after '.'", None),
                },
                _ => return self.fail(pos, "expected .x, .y or .z after '.'", None),
            };
            self.advance();
            node = Node::Member(Box::new(node), k);
        }
        Ok(node)
    }

    fn primary(&mut self) -> Result<Node, String> {
        let pos = self.pos();
        match self.advance() {
            Tok::Num(v) => Ok(Node::Const(V::S(v))),
            Tok::Sym('(') => {
                let e = self.expr()?;
                self.expect(')')?;
                Ok(e)
            }
            Tok::Ident(name) => {
                if *self.tok() == Tok::Sym('(') {
                    return self.call(&name, pos);
                }
                if name == "pi" {
                    return Ok(Node::Const(V::S(PI)));
                }
                if let Some(k) = INPUTS.iter().position(|&s| s == name) {
                    return Ok(Node::Slot(k));
                }
                if let Some(k) = self.vars.iter().position(|s| *s == name) {
                    return Ok(Node::Slot(FIRST_VAR_SLOT + k));
                }
                let hint = suggest(&name, INPUTS.iter().copied().chain(["pi"]).chain(self.vars.iter().map(String::as_str)));
                self.fail(pos, format!("unknown name '{name}'"), hint)
            }
            Tok::Str(_) => self.fail(pos, "quoted text is only allowed in hex(), angle() and radius()", None),
            _ => self.fail(pos, "expected a number, a name or a function call", None),
        }
    }

    fn call(&mut self, name: &str, pos: usize) -> Result<Node, String> {
        self.expect('(')?;
        if matches!(name, "hex" | "angle" | "radius") {
            let arg_pos = self.pos();
            let Tok::Str(text) = self.advance() else {
                return self.fail(arg_pos, format!("{name}() needs a quoted argument"), None);
            };
            self.expect(')')?;
            return match name {
                "hex" => match parse_hex(&text) {
                    Some(c) => Ok(Node::Const(V::C(c))),
                    None => Err(report(&self.chars, arg_pos, "hex() needs a colour like \"#c0ffee\"", None)),
                },
                _ => {
                    let axis = match text.as_str() {
                        "x" => 0.0,
                        "y" => 1.0,
                        "z" => 2.0,
                        _ => return Err(report(&self.chars, arg_pos, "the axis must be \"x\", \"y\" or \"z\"", None)),
                    };
                    let func = if name == "angle" { Func::Angle } else { Func::Radius };
                    Ok(Node::Call(func, vec![Node::Const(V::S(axis))]))
                }
            };
        }
        let Some((func, min, max)) = spec(name) else {
            let hint = suggest(name, NAMES.iter().copied());
            return self.fail(pos, format!("unknown function '{name}'"), hint);
        };
        let mut args = Vec::new();
        if *self.tok() != Tok::Sym(')') {
            loop {
                args.push(self.expr()?);
                if *self.tok() == Tok::Sym(',') {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.expect(')')?;
        if args.len() < min || args.len() > max {
            let want = if min == max { format!("{min}") } else { format!("{min} to {max}") };
            return self.fail(pos, format!("{name}() takes {want} arguments, got {}", args.len()), None);
        }
        if matches!(func, Func::Fbm | Func::Ridged | Func::Turb | Func::Bricks) && args.len() == 1 {
            args.push(Node::Const(V::S(4.0)));
        }
        if func == Func::Bricks3 && args.len() == 2 {
            args.push(Node::Const(V::S(4.0)));
        }
        Ok(Node::Call(func, args))
    }
}

/// Name, argument count range, for every generic function (hex/angle/radius are parsed apart).
fn spec(name: &str) -> Option<(Func, usize, usize)> {
    use Func::*;
    Some(match name {
        "noise" => (Noise, 1, 1),
        "fbm" => (Fbm, 1, 2),
        "ridged" => (Ridged, 1, 2),
        "turb" => (Turb, 1, 2),
        "cells" => (Cells, 1, 1),
        "cells2" => (Cells2, 1, 1),
        "cellid" => (CellId, 1, 1),
        "warp" => (Warp, 3, 3),
        "mix" => (Mix, 3, 3),
        "smoothstep" => (Smoothstep, 3, 3),
        "step" => (Step, 2, 2),
        "clamp" => (Clamp, 3, 3),
        "abs" => (Abs, 1, 1),
        "sin" => (Sin, 1, 1),
        "cos" => (Cos, 1, 1),
        "tan" => (Tan, 1, 1),
        "fract" => (Fract, 1, 1),
        "floor" => (Floor, 1, 1),
        "sqrt" => (Sqrt, 1, 1),
        "pow" => (Pow, 2, 2),
        "min" => (Min, 2, 2),
        "max" => (Max, 2, 2),
        "length" => (Length, 1, 1),
        "dot" => (Dot, 2, 2),
        "normalize" => (Normalize, 1, 1),
        "rgb" | "vec3" => (Rgb, 3, 3),
        "hsv" => (Hsv, 3, 3),
        "ramp" => (Ramp, 3, MAX_ARGS),
        "stripes" => (Stripes, 2, 2),
        "checker" => (Checker, 1, 1),
        "hexgrid" => (HexGrid, 1, 1),
        "bricks" => (Bricks, 1, 2),
        "hexgrid3" => (HexGrid3, 2, 2),
        "bricks3" => (Bricks3, 2, 3),
        _ => return None,
    })
}

fn parse_hex(text: &str) -> Option<[f64; 3]> {
    let h = text.strip_prefix('#').unwrap_or(text);
    let full: String = match h.len() {
        6 => h.to_string(),
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        _ => return None,
    };
    let v = u32::from_str_radix(&full, 16).ok()?;
    Some([((v >> 16) & 255) as f64 / 255.0, ((v >> 8) & 255) as f64 / 255.0, (v & 255) as f64 / 255.0])
}

/// Closest candidate within a small edit distance, for "did you mean".
fn suggest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let limit = (name.chars().count() / 3).max(2);
    candidates
        .into_iter()
        .map(|c| (edit_distance(name, c), c))
        .filter(|(d, _)| *d <= limit)
        .min()
        .map(|(_, c)| c.to_string())
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, &cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

// ---------------------------------------------------------------------------------------------
// Evaluation

fn arr(v: V) -> [f64; 3] {
    match v {
        V::S(s) => [s; 3],
        V::C(c) => c,
    }
}

fn vec3(v: V) -> Vec3 {
    let a = arr(v);
    Vec3::new(a[0], a[1], a[2])
}

fn scalar(v: V) -> f64 {
    match v {
        V::S(s) => s,
        V::C(c) => (c[0] + c[1] + c[2]) / 3.0,
    }
}

fn comp(v: V, k: usize) -> f64 {
    match v {
        V::S(s) => s,
        V::C(c) => c[k],
    }
}

/// Applies `f` lane by lane; the result is a scalar only when every operand is.
fn zip2(a: V, b: V, f: impl Fn(f64, f64) -> f64) -> V {
    match (a, b) {
        (V::S(x), V::S(y)) => V::S(f(x, y)),
        _ => {
            let (x, y) = (arr(a), arr(b));
            V::C([f(x[0], y[0]), f(x[1], y[1]), f(x[2], y[2])])
        }
    }
}

fn map1(a: V, f: impl Fn(f64) -> f64) -> V {
    match a {
        V::S(x) => V::S(f(x)),
        V::C(c) => V::C([f(c[0]), f(c[1]), f(c[2])]),
    }
}

/// Applies `f` to the operands of each lane, broadcasting scalars.
fn lanes(args: &[V], f: impl Fn(&[f64]) -> f64) -> V {
    let mut t = [0.0f64; MAX_ARGS];
    if args.iter().all(|a| matches!(a, V::S(_))) {
        for (i, a) in args.iter().enumerate() {
            t[i] = comp(*a, 0);
        }
        return V::S(f(&t[..args.len()]));
    }
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        for (i, a) in args.iter().enumerate() {
            t[i] = comp(*a, k);
        }
        *o = f(&t[..args.len()]);
    }
    V::C(out)
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    if (b - a).abs() < 1e-12 {
        return if x >= a { 1.0 } else { 0.0 };
    }
    let u = ((x - a) / (b - a)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn eval(node: &Node, s: &[V], seed: u64) -> V {
    match node {
        Node::Const(v) => *v,
        Node::Slot(i) => s[*i],
        Node::Neg(a) => map1(eval(a, s, seed), |x| -x),
        Node::Bin(op, a, b) => {
            let (x, y) = (eval(a, s, seed), eval(b, s, seed));
            match op {
                Op::Add => zip2(x, y, |a, b| a + b),
                Op::Sub => zip2(x, y, |a, b| a - b),
                Op::Mul => zip2(x, y, |a, b| a * b),
                Op::Div => zip2(x, y, |a, b| if b.abs() < 1e-12 { 0.0 } else { a / b }),
                Op::Lt => zip2(x, y, |a, b| f64::from(u8::from(a < b))),
                Op::Gt => zip2(x, y, |a, b| f64::from(u8::from(a > b))),
            }
        }
        Node::Member(a, k) => V::S(comp(eval(a, s, seed), *k)),
        Node::Call(f, args) => {
            let mut buf = [V::S(0.0); MAX_ARGS];
            for (i, a) in args.iter().enumerate() {
                buf[i] = eval(a, s, seed);
            }
            call(*f, &buf[..args.len()], s, seed)
        }
    }
}

/// Fractal sum of value noise. `kind` picks plain (fbm), ridged or turbulent octaves.
fn fractal(p: Vec3, seed: u64, octaves: f64, kind: Func) -> f64 {
    let oct = octaves.round().clamp(1.0, 8.0) as u64;
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for k in 0..oct {
        let v = value_noise(p * freq, seed.wrapping_add(k * 1013));
        let term = match kind {
            Func::Ridged => 1.0 - (2.0 * v - 1.0).abs(),
            Func::Turb => (2.0 * v - 1.0).abs(),
            _ => v,
        };
        sum += term * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    ((sum / norm - 0.5) * 1.8 + 0.5).clamp(0.0, 1.0)
}

/// Distance to the nearest hexagon edge on the xy plane: 0 on an edge, 1 at a centre.
/// Hexagon centres sit on a lattice of spacing 1 (neighbours 1 apart).
fn hex_edge(x: f64, y: f64) -> f64 {
    let (rx, ry) = (1.0, 3f64.sqrt());
    let (hx, hy) = (0.5, ry * 0.5);
    let a = (x - rx * (x / rx).floor() - hx, y - ry * (y / ry).floor() - hy);
    let (bx, by) = (x - hx, y - hy);
    let b = (bx - rx * (bx / rx).floor() - hx, by - ry * (by / ry).floor() - hy);
    let g = if a.0 * a.0 + a.1 * a.1 < b.0 * b.0 + b.1 * b.1 { a } else { b };
    let k = 3f64.sqrt() * 0.5;
    let m = g.0.abs().max((0.5 * g.0 + k * g.1).abs()).max((-0.5 * g.0 + k * g.1).abs());
    (2.0 * (0.5 - m)).clamp(0.0, 1.0)
}

/// Brick pattern on a plane: 1 on mortar, 0 on brick faces. `rows` bricks stack per unit of v.
fn brick_edge(u: f64, v: f64, rows: f64) -> f64 {
    let y = v * rows.max(0.5);
    let offset = if (y.floor() as i64).rem_euclid(2) == 1 { 0.5 } else { 0.0 };
    let du = (u + offset).rem_euclid(1.0);
    let dv = y.rem_euclid(1.0);
    if du < 0.04 || dv < 0.1 { 1.0 } else { 0.0 }
}

/// Blends a 2D pattern over the three axis projections of `q`, weighted by the normal `n`
/// (each projection uses the axis pair from `axis_pair`), so the pattern follows the surface.
fn triplanar(q: [f64; 3], n: [f64; 3], pattern: impl Fn(f64, f64) -> f64) -> f64 {
    let w = [n[0].abs().powi(4), n[1].abs().powi(4), n[2].abs().powi(4)];
    let total = w[0] + w[1] + w[2];
    let w = if total > 1e-12 { w.map(|x| x / total) } else { [1.0 / 3.0; 3] };
    let sum: f64 = (0..3)
        .map(|axis| {
            let (u, v) = axis_pair(q, axis);
            w[axis] * pattern(u, v)
        })
        .sum();
    sum.clamp(0.0, 1.0)
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> [f64; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let i = h6.floor();
    let f = h6 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match (i as i64).rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// `ramp(t, c0, c1, ...)`: evenly spaced stops over t in 0..1.
fn ramp(a: &[V]) -> V {
    let stops = &a[1..];
    let segments = (stops.len() - 1) as f64;
    let t = scalar(a[0]).clamp(0.0, 1.0) * segments;
    let i = (t.floor() as usize).min(stops.len() - 2);
    let f = t - i as f64;
    zip2(stops[i], stops[i + 1], |x, y| x + (y - x) * f)
}

/// Points of the plane perpendicular to `axis`, as (u, v) with a right-handed turn.
fn axis_pair(q: [f64; 3], axis: usize) -> (f64, f64) {
    match axis {
        0 => (q[1], q[2]),
        1 => (q[2], q[0]),
        _ => (q[0], q[1]),
    }
}

fn call(f: Func, a: &[V], s: &[V], seed: u64) -> V {
    use Func::*;
    match f {
        Noise => V::S(value_noise(vec3(a[0]), seed)),
        Fbm | Ridged | Turb => V::S(fractal(vec3(a[0]), seed, scalar(a[1]), f)),
        Cells => V::S(worley(vec3(a[0]), seed).0),
        Cells2 => {
            let (f1, f2, _) = worley(vec3(a[0]), seed);
            V::S(f2 - f1)
        }
        CellId => V::S(worley(vec3(a[0]), seed).2),
        Warp => {
            let q = vec3(a[0]);
            let amount = scalar(a[1]);
            let r = q * scalar(a[2]);
            let w = |o: f64| fractal(r + Vec3::new(o, o * 1.7, o * 2.3), seed ^ 0xF00D, 3.0, Fbm) - 0.5;
            V::C([q.x + w(11.0) * amount, q.y + w(23.0) * amount, q.z + w(37.0) * amount])
        }
        Mix => lanes(a, |t| t[0] + (t[1] - t[0]) * t[2]),
        Smoothstep => lanes(a, |t| smoothstep(t[0], t[1], t[2])),
        Step => lanes(a, |t| if t[1] < t[0] { 0.0 } else { 1.0 }),
        Clamp => lanes(a, |t| t[0].max(t[1]).min(t[2])),
        Abs => map1(a[0], f64::abs),
        Sin => map1(a[0], f64::sin),
        Cos => map1(a[0], f64::cos),
        Tan => map1(a[0], f64::tan),
        Fract => map1(a[0], |x| x - x.floor()),
        Floor => map1(a[0], f64::floor),
        Sqrt => map1(a[0], |x| x.max(0.0).sqrt()),
        Pow => lanes(a, |t| {
            let r = t[0].powf(t[1]);
            if r.is_finite() {
                r
            } else {
                0.0
            }
        }),
        Min => lanes(a, |t| t[0].min(t[1])),
        Max => lanes(a, |t| t[0].max(t[1])),
        Length => V::S(vec3(a[0]).len()),
        Dot => V::S(vec3(a[0]).dot(vec3(a[1]))),
        Normalize => {
            let n = vec3(a[0]).normalized();
            V::C([n.x, n.y, n.z])
        }
        Rgb => V::C([scalar(a[0]), scalar(a[1]), scalar(a[2])]),
        Hsv => V::C(hsv_to_rgb(scalar(a[0]), scalar(a[1]), scalar(a[2]))),
        Ramp => ramp(a),
        Stripes => {
            let t = scalar(a[0]).rem_euclid(1.0);
            let w = scalar(a[1]).clamp(0.0, 1.0);
            V::S(1.0 - smoothstep(w - 0.02, w + 0.02, t))
        }
        Checker => {
            let q = vec3(a[0]);
            let c = (q.x.floor() + q.y.floor() + q.z.floor()) as i64;
            V::S(c.rem_euclid(2) as f64)
        }
        HexGrid => {
            let q = vec3(a[0]);
            V::S(hex_edge(q.x, q.y))
        }
        Bricks => {
            let q = vec3(a[0]);
            V::S(brick_edge(q.x, q.y, scalar(a[1])))
        }
        HexGrid3 => {
            let q = vec3(a[0]);
            V::S(triplanar([q.x, q.y, q.z], arr(a[1]), hex_edge))
        }
        Bricks3 => {
            let q = vec3(a[0]);
            let rows = scalar(a[2]);
            V::S(triplanar([q.x, q.y, q.z], arr(a[1]), |u, v| brick_edge(u, v, rows)))
        }
        Angle | Radius => {
            let (u, v) = axis_pair(arr(s[0]), scalar(a[0]) as usize);
            if f == Angle {
                V::S((v.atan2(u) / TAU).rem_euclid(1.0))
            } else {
                V::S(u.hypot(v))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str, p: Vec3) -> ExprOut {
        compile(src).expect("compiles").eval(p, Vec3::new(0.0, 0.0, 1.0), 0.0, 0)
    }

    #[test]
    fn constant_colour() {
        let out = run("color = rgb(1, 0, 0)", Vec3::ZERO);
        assert_eq!(out.color, Some([1.0, 0.0, 0.0]));
        assert_eq!(out.rough, None);
    }

    #[test]
    fn hex_and_hsv_colours() {
        let out = run("color = hex(\"#ff8000\")", Vec3::ZERO);
        let c = out.color.unwrap();
        assert!((c[1] - 128.0 / 255.0).abs() < 1e-6);
        let out = run("color = hsv(0, 1, 1)", Vec3::ZERO);
        assert_eq!(out.color, Some([1.0, 0.0, 0.0]));
    }

    #[test]
    fn precedence_and_components() {
        let out = run("height = 1 + 2 * p.x - -1", Vec3::new(3.0, 0.0, 0.0));
        assert_eq!(out.height, Some(8.0));
        let out = run("glow = (p < 2) + 0 * p", Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(out.glow, Some([1.0, 1.0, 1.0]));
    }

    #[test]
    fn statements_and_newlines() {
        let out = run("a = 2\nb = a * 3; height = b + a", Vec3::ZERO);
        assert_eq!(out.height, Some(8.0));
    }

    #[test]
    fn angle_and_radius() {
        let out = run("height = radius(\"z\")", Vec3::new(3.0, 4.0, 9.0));
        assert_eq!(out.height, Some(5.0));
        let out = run("height = angle(\"z\")", Vec3::new(0.0, 1.0, 0.0));
        assert!((out.height.unwrap() - 0.25).abs() < 1e-9);
    }

    #[test]
    fn errors_have_column_and_suggestion() {
        let err = compile("color = nosie(p)").unwrap_err();
        assert_eq!(err, "texture expr: unknown function 'nosie' at column 9 (did you mean 'noise'?)");
        let err = compile("veins = 1; color = rgb(veinz, 0, 0)").unwrap_err();
        assert!(err.contains("unknown name 'veinz' at column 24 (did you mean 'veins'?)"), "{err}");
        let err = compile("color = rgb(1, 0)").unwrap_err();
        assert!(err.contains("rgb() takes 3 arguments, got 2"), "{err}");
        let err = compile("color = 1 +").unwrap_err();
        assert!(err.contains("expected a number"), "{err}");
        let err = compile("color = rgb(1,0,0)\ncolor = rgb(1,0,@)").unwrap_err();
        assert!(err.contains("line 2, column 17"), "{err}");
        let err = compile("p = 1").unwrap_err();
        assert!(err.contains("built-in input"), "{err}");
        assert!(compile("veins = 1").unwrap_err().contains("no output set"));
    }

    #[test]
    fn triplanar_patterns_follow_the_normal() {
        let p = Vec3::new(0.37, -1.2, 2.9);
        // A +z normal reads the xy projection, exactly like the flat hexgrid.
        let flat = run("height = hexgrid(p*6)", p).height.unwrap();
        let tri = run("height = hexgrid3(p*6, n)", p).height.unwrap();
        assert!((flat - tri).abs() < 1e-12, "{flat} vs {tri}");
        // A +x normal reads the yz projection: shifting x must not change the pattern.
        let prog = compile("height = hexgrid3(p*6, n)").expect("compiles");
        let n = Vec3::new(1.0, 0.0, 0.0);
        let a = prog.eval(Vec3::new(0.2, 0.3, 0.4), n, 0.0, 0).height.unwrap();
        let b = prog.eval(Vec3::new(5.2, 0.3, 0.4), n, 0.0, 0).height.unwrap();
        assert!((a - b).abs() < 1e-12, "x shift changed a +x normal pattern: {a} vs {b}");
        // bricks3 defaults to four rows, like bricks.
        let two = run("height = bricks3(p*4, n)", p).height.unwrap();
        let three = run("height = bricks3(p*4, n, 4)", p).height.unwrap();
        assert!((two - three).abs() < 1e-12);
        let flat_bricks = run("height = bricks(p*4, 4)", p).height.unwrap();
        let tri_bricks = run("height = bricks3(p*4, n, 4)", p).height.unwrap();
        assert!((flat_bricks - tri_bricks).abs() < 1e-12);
    }

    #[test]
    fn functions_stay_in_range() {
        let p = Vec3::new(0.37, -1.2, 2.9);
        for src in [
            "height = fbm(p*3, 5)",
            "height = ridged(p*3)",
            "height = turb(p*3, 2)",
            "height = cells2(p*4)",
            "height = hexgrid(p*6)",
            "height = bricks(p*4, 4)",
            "height = hexgrid3(p*6, n)",
            "height = bricks3(p*4, n)",
            "height = stripes(p.x*6, 0.3)",
            "height = checker(p*2)",
            "height = angle(\"y\")",
            "height = smoothstep(0, 1, fract(p.x))",
        ] {
            let v = run(src, p).height.unwrap();
            assert!(v.is_finite() && (-1e-9..=1.0 + 1e-9).contains(&v), "{src} gave {v}");
        }
    }
}
