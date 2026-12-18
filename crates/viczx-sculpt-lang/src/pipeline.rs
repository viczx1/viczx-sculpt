//! viczx-sculpt-Pipe: Declarative pipeline modeling dialect (`name = prim(...) | op(...)`).
//!
//! Grammar overview:
//!   stmt  := ID '=' expr | expr
//!   expr  := pipe_item ('|' pipe_item)*
//!   item  := call | ID | scalar_expr | tuple | list
//!   call  := ID '(' [arg (',' arg)*] ')'
//!   arg   := [ID '='] expr

use viczx_sculpt_core::boolean::BoolOp;
use viczx_sculpt_core::math::{Aabb, Vec3};
use viczx_sculpt_core::selector::{EdgeSelector, FaceSelector};
use viczx_sculpt_core::{PolyMesh, Scene};
use std::collections::HashMap;
use std::sync::Arc;
use std::f64::consts::PI;

#[derive(Default)]
struct ArgNames {
    pos: Vec<Option<String>>,
    kw: HashMap<String, String>,
}

type ParsedCallArgs = (Vec<Val>, HashMap<String, Val>, ArgNames);

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Num(f64),
    Str(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Eq,
    Pipe,
    Plus,
    Minus,
    Star,
    Percent,
    Slash,
    Newline,
    Eof,
}

impl Tok {
    fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("identifier '{s}'"),
            Tok::Num(v) => format!("number '{v}'"),
            Tok::Str(s) => format!("string \"{s}\""),
            Tok::LParen => "'('".into(),
            Tok::RParen => "')'".into(),
            Tok::LBracket => "'['".into(),
            Tok::RBracket => "']'".into(),
            Tok::Comma => "','".into(),
            Tok::Eq => "'='".into(),
            Tok::Pipe => "'|'".into(),
            Tok::Plus => "'+'".into(),
            Tok::Minus => "'-'".into(),
            Tok::Star => "'*'".into(),
            Tok::Percent => "'%'".into(),
            Tok::Slash => "'/'".into(),
            Tok::Newline => "end of line".into(),
            Tok::Eof => "end of input".into(),
        }
    }
}

fn tokenize(src: &str) -> Result<Vec<(Tok, usize)>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut line = 1usize;
    let mut depth = 0i32;

    while i < chars.len() {
        let c = chars[i];
        if c == ' ' || c == '\t' || c == '\r' {
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < chars.len() && chars[i + 1] == '\n' {
            i += 2;
            line += 1;
            continue;
        }
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '\n' {
            line += 1;
            i += 1;
            if depth == 0 {
                // Consume the entire contiguous run of whitespace/newlines/comments in O(N) total
                // time; if the next real character is '|', suppress the newline (multi-line pipe).
                while i < chars.len() {
                    if chars[i] == '\n' {
                        line += 1;
                        i += 1;
                    } else if chars[i] == ' ' || chars[i] == '\t' || chars[i] == '\r' {
                        i += 1;
                    } else if chars[i] == '#' {
                        while i < chars.len() && chars[i] != '\n' {
                            i += 1;
                        }
                    } else {
                        break;
                    }
                }
                if i < chars.len() && chars[i] == '|' {
                    continue;
                }
                out.push((Tok::Newline, line));
            }
            continue;
        }
        match c {
            '(' => { depth += 1; out.push((Tok::LParen, line)); i += 1; }
            ')' => { depth -= 1; out.push((Tok::RParen, line)); i += 1; }
            '[' => { depth += 1; out.push((Tok::LBracket, line)); i += 1; }
            ']' => { depth -= 1; out.push((Tok::RBracket, line)); i += 1; }
            ',' => { out.push((Tok::Comma, line)); i += 1; }
            '=' => { out.push((Tok::Eq, line)); i += 1; }
            '|' => { out.push((Tok::Pipe, line)); i += 1; }
            '+' => { out.push((Tok::Plus, line)); i += 1; }
            '-' => { out.push((Tok::Minus, line)); i += 1; }
            '*' => { out.push((Tok::Star, line)); i += 1; }
            '/' => { out.push((Tok::Slash, line)); i += 1; }
            '%' => { out.push((Tok::Percent, line)); i += 1; }
            ';' => { out.push((Tok::Newline, line)); i += 1; }
            '"' | '\'' => {
                let q = c;
                i += 1;
                let mut s = String::new();
                while i < chars.len() && chars[i] != q {
                    s.push(chars[i]);
                    i += 1;
                }
                if i >= chars.len() {
                    return Err(format!("line {line}: unterminated string literal"));
                }
                i += 1;
                out.push((Tok::Str(s), line));
            }
            c if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) => {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_digit()
                        || chars[i] == '.'
                        || chars[i] == 'e'
                        || chars[i] == 'E'
                        || ((chars[i] == '+' || chars[i] == '-')
                            && i > start
                            && (chars[i - 1] == 'e' || chars[i - 1] == 'E')))
                {
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                let v: f64 = s.parse().map_err(|_| format!("line {line}: invalid number '{s}'"))?;
                // `1e999` parses fine but overflows to inf, which would leak into geometry and exports.
                if !v.is_finite() {
                    return Err(format!("line {line}: non-finite number '{s}' (out of range)"));
                }
                out.push((Tok::Num(v), line));
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                out.push((Tok::Ident(s), line));
            }
            _ => return Err(format!("line {line}: unexpected character '{c}'")),
        }
    }
    out.push((Tok::Eof, line));
    Ok(out)
}

#[derive(Debug, Clone)]
enum Val {
    Num(f64),
    Bool(bool),
    Str(String),
    List(Vec<Val>),
    /// Shared with the scene part and the variable it came from, so reading a part into a
    /// boolean costs no copy of its mesh.
    Mesh(Arc<PolyMesh>),
}

impl Val {
    fn as_num(&self, ctx: &str) -> Result<f64, String> {
        match self {
            Val::Num(n) => Ok(*n),
            _ => Err(format!("{ctx}: expected number")),
        }
    }
    fn as_bool(&self, ctx: &str) -> Result<bool, String> {
        match self {
            Val::Bool(b) => Ok(*b),
            Val::Num(n) => Ok(*n != 0.0),
            _ => Err(format!("{ctx}: expected bool")),
        }
    }
    fn as_str(&self, ctx: &str) -> Result<&str, String> {
        match self {
            Val::Str(s) => Ok(s.as_str()),
            _ => Err(format!("{ctx}: expected string")),
        }
    }
    fn as_vec3(&self, ctx: &str) -> Result<Vec3, String> {
        match self {
            Val::List(v) if v.len() == 3 => Ok(Vec3::new(
                v[0].as_num(ctx)?,
                v[1].as_num(ctx)?,
                v[2].as_num(ctx)?,
            )),
            _ => Err(format!("{ctx}: expected 3-tuple (x, y, z)")),
        }
    }
    fn as_rgba(&self, ctx: &str) -> Result<[f32; 4], String> {
        match self {
            Val::List(v) if v.len() == 3 => Ok([
                v[0].as_num(ctx)? as f32,
                v[1].as_num(ctx)? as f32,
                v[2].as_num(ctx)? as f32,
                1.0,
            ]),
            Val::List(v) if v.len() == 4 => Ok([
                v[0].as_num(ctx)? as f32,
                v[1].as_num(ctx)? as f32,
                v[2].as_num(ctx)? as f32,
                v[3].as_num(ctx)? as f32,
            ]),
            _ => Err(format!("{ctx}: expected RGB (r, g, b) or RGBA (r, g, b, a) tuple")),
        }
    }
    fn as_vec3_list(&self, ctx: &str) -> Result<Vec<Vec3>, String> {
        match self {
            Val::List(v) if v.len() == 3 && matches!(v[0], Val::Num(_)) => {
                Ok(vec![self.as_vec3(ctx)?])
            }
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(it.as_vec3(ctx)?);
                }
                Ok(out)
            }
            _ => Err(format!("{ctx}: expected (x,y,z) or [(x,y,z), ...]")),
        }
    }
    fn as_vec2_list(&self, ctx: &str) -> Result<Vec<(f64, f64)>, String> {
        match self {
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    match it {
                        Val::List(p) if p.len() == 2 => {
                            out.push((p[0].as_num(ctx)?, p[1].as_num(ctx)?));
                        }
                        _ => return Err(format!("{ctx}: expected list of (a, b) pairs")),
                    }
                }
                Ok(out)
            }
            _ => Err(format!("{ctx}: expected list of (a, b) pairs")),
        }
    }
    fn as_mesh(&self, ctx: &str) -> Result<PolyMesh, String> {
        match self {
            Val::Mesh(m) => Ok((**m).clone()),
            _ => Err(format!("{ctx}: expected mesh")),
        }
    }
}

const MAX_PARSE_DEPTH: usize = 128;
const MAX_BATCH_POINTS: usize = 512;

/// Every item of a non-empty list as a mesh (a list piped or passed where a mesh is expected).
fn mesh_list(items: Vec<Val>, ctx: &str) -> Result<Vec<PolyMesh>, String> {
    if items.is_empty() {
        return Err(format!("{ctx}: expected mesh, got an empty list"));
    }
    if items.len() > MAX_BATCH_POINTS {
        return Err(format!("{ctx}: list of {} meshes exceeds limit ({MAX_BATCH_POINTS})", items.len()));
    }
    items
        .into_iter()
        .enumerate()
        .map(|(i, v)| match v {
            Val::Mesh(m) => Ok(Arc::unwrap_or_clone(m)),
            _ => Err(format!("{ctx}: expected mesh or list of meshes (item {i} is not a mesh)")),
        })
        .collect()
}
const MAX_COMP_ITERS: usize = 512;
const MAX_TOTAL_COMP_STEPS: usize = 8192;
const MAX_MACRO_DEPTH: usize = 16;
const MAX_MACRO_CALLS: usize = 2048;

/// Count-like arguments (segs, levels, n, degree) must be whole non-negative integers.
/// Parses `rings` rows: (z, rx, ry), (z, rx, ry, n) or (z, rx, ry, n, cx, cy).
fn parse_ring_rows(v: &Val, n_default: f64, ctx: &str) -> Result<Vec<viczx_sculpt_core::shaping::RingRow>, String> {
    let Val::List(items) = v else {
        return Err(format!("{ctx}: rows must be a list of (z, rx, ry[, n[, cx, cy]])"));
    };
    let mut out = Vec::with_capacity(items.len());
    for it in items {
        let Val::List(f) = it else {
            return Err(format!("{ctx}: each row must be (z, rx, ry[, n[, cx, cy]])"));
        };
        if !(3..=6).contains(&f.len()) {
            return Err(format!("{ctx}: each row must be (z, rx, ry), (z, rx, ry, n) or (z, rx, ry, n, cx, cy)"));
        }
        let g = |i: usize, def: f64| -> Result<f64, String> { f.get(i).map_or(Ok(def), |x| x.as_num(ctx)) };
        out.push(viczx_sculpt_core::shaping::RingRow {
            z: g(0, 0.0)?,
            rx: g(1, 0.0)?,
            ry: g(2, 0.0)?,
            n: g(3, n_default)?,
            cx: g(4, 0.0)?,
            cy: g(5, 0.0)?,
        });
    }
    Ok(out)
}

/// `x`, `y` or `z` for axis-style keywords.
fn axis_char(s: &str, ctx: &str) -> Result<char, String> {
    match s {
        "x" | "y" | "z" => Ok(s.chars().next().unwrap_or('z')),
        _ => Err(format!("{ctx}: axis must be x, y or z (got '{s}')")),
    }
}

fn whole_count(v: f64, ctx: &str) -> Result<usize, String> {
    if v.is_finite() && v >= 0.0 && v.fract() == 0.0 && v <= 1.0e9 {
        Ok(v as usize)
    } else {
        Err(format!("{ctx}: count arguments (segs, levels, n, degree) must be whole numbers >= 0 (got {v})"))
    }
}

/// Whole signed integer helper for `range(start, stop, step)` bounds.
fn whole_int(v: f64, ctx: &str) -> Result<i64, String> {
    if v.is_finite() && v.fract() == 0.0 && v.abs() <= 1.0e9 {
        Ok(v as i64)
    } else {
        Err(format!("{ctx}: range bounds/step must be finite whole integers (got {v})"))
    }
}

/// Orients a z-axis primitive (cyl/cone/pipe) along `axis=` x, y or z in any case (default z).
/// Any other value is an error, never a silent z.
fn orient_along_axis(m: &mut PolyMesh, axis: Option<&Val>, ctx: &str) -> Result<(), String> {
    match axis {
        None => {}
        Some(Val::Str(s)) => match s.to_lowercase().as_str() {
            "x" => m.rotate_deg(0.0, 90.0, 0.0),
            "y" => m.rotate_deg(90.0, 0.0, 0.0),
            "z" => {}
            _ => return Err(format!("{ctx}: invalid axis '{s}' (use x, y, z)")),
        },
        // A bare x, y or z that names a variable or part arrives here as that value.
        Some(v) => {
            let got = match v {
                Val::Num(n) => n.to_string(),
                Val::Bool(b) => b.to_string(),
                Val::List(_) => "a list".into(),
                _ => "a mesh".into(),
            };
            return Err(format!("{ctx}: invalid axis: got {got}, not x, y or z (quote the axis if a variable or part has that name)"));
        }
    }
    Ok(())
}

fn check_finite(v: f64, ctx: &str) -> Result<f64, String> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("{ctx}: non-finite numeric result ({v})"))
    }
}

/// The axis of radial and deform, given by keyword or position: z when absent, else the first
/// letter of a string, as mirror and align read it; the kernel refuses a letter other than x, y or
/// z. Any other value used to mean z.
fn axis_letter(v: Option<&Val>, ctx: &str) -> Result<char, String> {
    let got = match v {
        None => return Ok('z'),
        Some(Val::Str(s)) => return s.chars().next().ok_or_else(|| format!("{ctx}: invalid axis '' (use x, y, z)")),
        // A bare x, y or z that names a variable or part arrives here as that value.
        Some(Val::Num(n)) => n.to_string(),
        Some(Val::Bool(b)) => b.to_string(),
        Some(Val::List(_)) => "a list".to_string(),
        Some(Val::Mesh(_)) => "a mesh".to_string(),
    };
    Err(format!("{ctx}: invalid axis: got {got}, not x, y or z (quote the axis if a variable or part has that name)"))
}

/// A result of `-0.0` becomes `0.0`, so it never prints or exports as `-0`.
fn no_negative_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

/// Result of a new maths function: an error if not finite (as `sqrt`), and `0.0` for `-0.0`.
fn finite_result(v: f64, ctx: &str) -> Result<Val, String> {
    Ok(Val::Num(no_negative_zero(check_finite(v, ctx)?)))
}

/// `a % b` as in Python: the remainder takes the sign of `b`, so `-1 % 3` is 2. `None` when `b` is 0.
fn floored_rem(a: f64, b: f64) -> Option<f64> {
    if b == 0.0 {
        return None;
    }
    let r = a % b;
    let r = if r != 0.0 && (r < 0.0) != (b < 0.0) { r + b } else { r };
    Some(no_negative_zero(r))
}

/// SplitMix64 finaliser: every input bit affects every output bit.
fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A `rand` argument must be a whole number within 2^32. Platform maths (`sin`, `cos`, `atan2`, `pow`)
/// can differ in the last bit between native and WASM; below 2^32 that cannot turn one whole number into
/// another, so such a value passed straight in fails on at least one target (from 2^52 up every double is
/// whole). A whole number computed from it (`round`, a subtraction) can still differ between targets.
/// The message leaves the value out: the targets print it with different digits.
fn rand_arg(v: f64, arg: &str, ctx: &str) -> Result<f64, String> {
    if v.fract() == 0.0 && v.abs() <= 4_294_967_296.0 {
        Ok(v)
    } else {
        Err(format!("{ctx}: {arg} must be a whole number from -2^32 to 2^32, such as a loop index or a literal seed"))
    }
}

/// `rand(i, seed)`: a number in `[0, 1)` fixed by its two arguments. There is no generator state,
/// so the same arguments give the same number on every run and platform, whatever the call order.
fn seeded_rand(i: f64, seed: f64) -> f64 {
    let h = mix64(no_negative_zero(i).to_bits() ^ mix64(no_negative_zero(seed).to_bits()));
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn edit_distance(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bb.len()).collect();
    let mut curr = vec![0usize; bb.len() + 1];
    for (i, &ca) in ab.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bb.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bb.len()]
}

fn check_allowed_kwargs(kw: &HashMap<String, Val>, allowed: &[&str], ctx: &str) -> Result<(), String> {
    if kw.is_empty() {
        return Ok(());
    }
    let mut unknown: Vec<&str> = kw
        .keys()
        .map(|k| k.as_str())
        .filter(|k| !allowed.contains(k))
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    unknown.sort_unstable();
    let first = unknown[0];
    let suggestion = allowed
        .iter()
        .map(|&cand| (edit_distance(first, cand), cand))
        .filter(|&(d, _)| d <= 2)
        .min_by_key(|&(d, _)| d)
        .map(|(_, cand)| format!(" — did you mean '{cand}'?"))
        .unwrap_or_default();
    if allowed.is_empty() {
        Err(format!("{ctx}: unknown keyword argument '{first}' (accepts positional arguments only)"))
    } else {
        Err(format!(
            "{ctx}: unknown keyword argument '{first}'{suggestion} (valid: {})",
            allowed.join(", ")
        ))
    }
}

fn warn_if_clamped(scene: &mut Scene, op: &str, param: &str, requested: usize, lo: usize, hi: usize) {
    if requested < lo || requested > hi {
        let clamped = requested.clamp(lo, hi);
        scene.push_warning(format!(
            "{op}: {param}={requested} clamped to {clamped} (supported range {lo}..={hi})"
        ));
    }
}

/// Maximum number of positional arguments each function accepts.
fn max_call_positional(name: &str) -> Option<usize> {
    Some(match name {
        "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "abs" | "deg" | "rad" => 1,
        "atan2" => 2,
        "floor" | "ceil" | "round" => 1,
        "pow" | "rand" => 2,
        "len" => 1,
        "offset2d" => 2,
        "clamp" => 3,
        "bezier" => 2,
        "nurbs" | "bspline" => 3,
        "clearance" | "section" => 2,
        "features" | "facts" => 1,
        "checkpoint" | "rollback" | "del" | "remove" | "units" | "unit" => 1,
        "allow" => 3,
        "camera" => 0,
        "creature" => 1,
        "column" | "arch" | "wall" | "roof" => 4,
        "scatter" => 1,
        "human" => 3,
        "light" => 1,
        "undo" => 0,
        "box" => 3,
        "plane" => 4,
        "cyl" | "cylinder" | "prism" => 4,
        "cone" | "frustum" => 4,
        "sphere" => 2,
        "torus" => 3,
        "revolve" => 2,
        "rings" => 1,
        "smooth_profile" => 2,
        "arc_tube" => 7,
        "tube" => 3,
        "extrude2d" => 3,
        "pipe" | "hollow_cyl" => 5,
        "loft" => 3,
        "sheet" => 3,
        "thread" | "helix" => 5,
        "sweep" => 2,
        "text3d" | "text" => 3,
        "gear" => 5,
        "load_scene" | "load_solid" => 2,
        "load" | "import" => 2,
        "pivot" => 2,
        "smooth" => 3,
        "flat" => 1,
        _ => return None,
    })
}

/// `[(name, (hx,hy,hz), (tx,ty,tz), parent), ...]` -> rig bone specs.
fn parse_bone_specs(v: &Val, ctx: &str) -> Result<Vec<viczx_sculpt_core::rig::BoneSpec>, String> {
    let Val::List(items) = v else {
        return Err(format!("{ctx}: expected a list of (name, head, tail, parent) tuples"));
    };
    let v3 = |x: &Val| -> Result<[f64; 3], String> {
        let p = x.as_vec3(ctx)?;
        Ok([p.x, p.y, p.z])
    };
    items
        .iter()
        .map(|it| match it {
            Val::List(t) if t.len() == 4 => {
                Ok((t[0].as_str(ctx)?.to_string(), v3(&t[1])?, v3(&t[2])?, t[3].as_str(ctx)?.to_string()))
            }
            _ => Err(format!("{ctx}: each bone is (\"name\", (hx,hy,hz), (tx,ty,tz), \"parent\")")),
        })
        .collect()
}

/// Most positional arguments each pipeline op reads (not counting the piped mesh).
fn max_pipe_positional(op_name: &str) -> Option<usize> {
    Some(match op_name {
        "add" | "union" | "cut" | "sub" | "diff" | "intersect" => 1,
        "bevel" => 3,
        "shell" | "extrude" | "subsurf" | "subdiv" => 2,
        "inset" => 3,
        "move" | "translate" | "rot" | "rotate" | "scale" => 3,
        "color" => 4,
        "align_z0" => 1,
        "align" => 3,
        "on" | "place_on" | "stick" => 2,
        "mat" | "material" => 5,
        "mirror" => 2,
        "pattern_linear" | "array" | "pattern_radial" | "radial" => 3,
        "decimate" | "lod" | "remesh" | "group" => 1,
        "budget" | "uv_box" | "paint" | "layer" | "anim" | "fur" => 1,
        "wrap" => 1,
        "ribs" => 2,
        "rig" | "pose" => 1,
        "displace" | "rock" | "stairs" => 4,
        "terrain" => 7,
        "flat" => 0,
        "hull" => 0,
        "pivot" => 1,
        "smooth" | "unwrap" | "uv" => 2,
        "vcolor" | "bake_color" => 1,
        "solidify" | "deform" | "bisect" => 3,
        _ => return None,
    })
}

fn check_positional_count(n: usize, max: Option<usize>, allowed_kw: Option<&[&str]>, ctx: &str) -> Result<(), String> {
    let Some(max) = max else { return Ok(()) };
    if n <= max {
        return Ok(());
    }
    let kws = match allowed_kw {
        Some(k) if !k.is_empty() => format!("; keywords: {}", k.join(", ")),
        _ => String::new(),
    };
    Err(format!("{ctx}: takes at most {max} positional argument(s), got {n}{kws}"))
}

/// `slots` names the parameter each positional argument fills, in order. Fails when there are more
/// positional arguments than slots, or when a filled slot's parameter is also given by keyword. Such
/// an argument used to be ignored: deform("curve", path=p, "x") warped along z.
fn check_positional_slots(n: usize, slots: &[&str], kw: &HashMap<String, Val>, ctx: &str) -> Result<(), String> {
    if n > slots.len() {
        return Err(format!("{ctx}: takes at most {} positional argument(s) ({}), got {n}", slots.len(), slots.join(", ")));
    }
    match slots[..n].iter().find(|s| kw.contains_key(**s)) {
        Some(s) => Err(format!("{ctx}: parameter '{s}' passed both positionally and by keyword (positional order: {})", slots.join(", "))),
        None => Ok(()),
    }
}

const CALL_NAMES: &[&str] = &[
    "box", "plane", "cyl", "cylinder", "prism", "cone", "frustum", "sphere", "torus", "revolve", "rings", "column", "arch", "wall", "roof", "scatter", "human", "smooth_profile", "arc_tube", "tube", "extrude2d",
    "pipe", "hollow_cyl", "loft", "sheet", "thread", "helix", "sweep", "text3d", "text", "gear", "creature", "load", "import", "load_scene", "load_solid", "bezier", "nurbs",
    "bspline", "clearance", "section", "features", "facts", "checkpoint", "rollback", "undo", "units", "unit", "del", "remove", "allow", "camera", "light", "group", "inst", "instance", "sqrt", "sin",
    "cos", "tan", "asin", "acos", "atan", "atan2", "abs", "deg", "rad", "floor", "ceil", "round", "min", "max", "clamp", "pow", "rand", "len", "offset2d",
];

const PIPE_OP_NAMES: &[&str] = &[
    "add", "union", "cut", "sub", "diff", "intersect", "bevel", "shell", "extrude", "inset", "subsurf",
    "subdiv", "move", "translate", "rot", "rotate", "scale", "align_z0", "align", "on", "place_on", "stick", "mat", "material",
    "color", "mirror", "pattern_linear", "array", "pattern_radial", "radial", "decimate", "lod", "smooth", "flat",
    "solidify", "deform", "unwrap", "uv", "vcolor", "bake_color", "remesh", "bisect", "pivot", "group", "paint", "layer", "blend", "hull",
    "rig", "anim", "pose", "wrap", "ribs", "fur",
];

/// " — did you mean 'x'?" for the closest known name, plus the full list of accepted names.
fn unknown_name_hint(name: &str, known: &[&str]) -> String {
    let lower = name.to_lowercase();
    let best = known.iter().map(|k| (edit_distance(&lower, k), *k)).min();
    let suggestion = match best {
        Some((d, k)) if d <= 2.max(name.len() / 3) => format!(" (did you mean '{k}'?)"),
        _ => String::new(),
    };
    format!("{suggestion}; accepted: {}", known.join(", "))
}

/// Append a compact 1-line usage signature when a progressive-topic op fails so agents can self-correct without an extra `inspect(topic=...)` turn.
fn attach_topic_usage_hint(name: &str, err: String) -> String {
    if let Some(usage) = crate::op_usage_hint(name) {
        if !err.contains("usage:") {
            return format!("{err} (usage: {usage})");
        }
    }
    err
}

fn is_reserved_constant(name: &str) -> bool {
    matches!(name, "true" | "True" | "false" | "False" | "pi" | "PI")
}

fn is_bare_selector_kw(id: &str) -> bool {
    matches!(
        id,
        "vertical"
            | "horizontal"
            | "top_rim"
            | "bottom_rim"
            | "outer_rim"
            | "rim"
            | "sharp"
            | "boundary"
            | "all"
            | "top"
            | "bottom"
            | "front"
            | "back"
            | "left"
            | "right"
            | "sides"
            | "side"
            | "x"
            | "y"
            | "z"
            | "min"
            | "center"
            | "mid"
            | "max"
    )
}

fn is_builtin_name(name: &str) -> bool {
    CALL_NAMES.contains(&name)
        || PIPE_OP_NAMES.contains(&name)
        || matches!(name, "def" | "for" | "in" | "range")
        || is_reserved_constant(name)
}

fn allowed_call_kwargs(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "creature" => &["pose", "size", "coat", "colors", "seed", "tris", "rig"],
        "column" => &["r", "h", "height", "radius", "flutes", "base"],
        "arch" => &["w", "h", "width", "height", "depth", "d", "thick", "t"],
        "wall" => &["w", "h", "width", "height", "t", "thick", "thickness", "openings"],
        "roof" => &["w", "d", "h", "width", "depth", "height", "style"],
        "scatter" => &["item", "on", "n", "seed", "align", "scale_min", "scale_max", "mask"],
        "human" => &["height", "build", "pose"],
        "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "abs" | "deg" | "rad" => &["x"],
        "atan2" => &["y", "x"],
        "offset2d" => &["points", "pts", "d", "offset"],
        "floor" | "ceil" | "round" => &["x"],
        "min" | "max" => &[],
        "clamp" => &["x", "lo", "hi"],
        "pow" => &["base", "exp"],
        "rand" => &["i", "seed"],
        "bezier" => &["points", "pts", "segs", "segments"],
        "nurbs" | "bspline" => &["points", "pts", "degree", "deg", "segs", "segments", "weights"],
        "clearance" => &["a", "b"],
        "section" => &["part", "p", "z"],
        "features" | "facts" => &["part", "p"],
        "checkpoint" | "rollback" | "del" | "remove" => &["name", "tag"],
        "group" => &["path", "name", "parts", "children"],
        "inst" | "instance" => &["part", "mesh", "proto", "at", "pos", "rot", "rotate", "scale", "group", "parent", "name"],
        "units" | "unit" => &["name", "unit"],
        "allow" => &[],
        "camera" => &["at", "look", "fov"],
        "light" => &["at", "look", "color", "intensity", "angle"],
        "undo" => &[],
        "box" => &["sx", "x", "w", "width", "sy", "y", "d", "depth", "sz", "z", "h", "height", "rot", "rotate", "at", "center", "z0"],
        "plane" => &["sx", "x", "w", "width", "sy", "y", "d", "depth", "nx", "ny", "rot", "rotate", "at", "center", "z0"],
        "cyl" | "cylinder" | "prism" => &["r", "radius", "h", "height", "len", "length", "segs", "segments", "sides", "axis", "rot", "rotate", "at", "center", "z0"],
        "cone" | "frustum" => &["r0", "r_bot", "r_bottom", "r1", "r_top", "h", "height", "segs", "segments", "axis", "rot", "rotate", "at", "center", "z0"],
        "sphere" => &["r", "radius", "segs", "segments", "rings", "rot", "rotate", "at", "center", "z0"],
        "torus" => &["R", "major", "r", "minor", "segs", "segments", "rings", "rot", "rotate", "at", "center", "z0"],
        "revolve" => &["profile", "points", "pts", "segs", "segments", "rot", "rotate", "at", "center", "z0"],
        "rings" => &["rows", "n", "segs", "segments", "smooth", "cap", "round_caps", "x", "y"],
        "smooth_profile" => &["points", "pts", "segs", "segments", "closed"],
        "arc_tube" => &["center", "at", "rx", "r_x", "rz", "r_z", "start", "start_deg", "a0", "end", "end_deg", "a1", "r", "tube_r", "radius", "segs", "segments", "arc_segs", "rot", "rotate", "z0"],
        "tube" => &["points", "pts", "r", "radius", "segs", "segments", "closed", "rot", "rotate", "at", "center", "z0"],
        "extrude2d" => &["points", "pts", "z0", "z1", "holes", "rot", "rotate", "at", "center"],
        "pipe" | "hollow_cyl" => &["r_out", "ro", "outer", "r", "r_in", "ri", "inner", "h", "height", "len", "length", "segs", "segments", "axis", "rot", "rotate", "at", "center", "z0"],
        "loft" => &["sections", "profiles", "segs", "segments", "thickness", "t", "wall", "align", "rot", "rotate", "at", "center", "z0"],
        "sheet" => &["rows", "grid", "points", "pts", "thickness", "t", "wall", "wrap_u", "closed", "rot", "rotate", "at", "center", "z0"],
        "thread" | "helix" => &["r_minor", "r_min", "r_in", "r0", "r", "r_major", "r_maj", "r_out", "r1", "pitch", "p", "turns", "n", "segs", "segments", "rot", "rotate", "at", "center", "z0"],
        "sweep" => &["profile", "path", "closed", "scale_end", "taper", "twist", "twist_deg", "rot", "rotate", "at", "center", "z0"],
        "text3d" | "text" => &["text", "size", "h", "height", "depth", "d", "t", "font", "rot", "rotate", "at", "center", "z0"],
        "gear" => &["teeth", "z", "n", "module", "m", "h", "height", "pressure_angle", "pa", "bore", "bore_r", "helix", "rot", "rotate", "at", "center", "z0"],
        "load_scene" | "load_solid" => &["path", "yup"],
        "load" | "import" => &["path", "file", "yup", "rot", "rotate", "at", "center", "z0"],
        "pivot" => &["mode", "at"],
        "smooth" => &["angle", "weighted"],
        "flat" => &[],
        _ => return None,
    })
}

fn allowed_pipe_kwargs(op_name: &str) -> Option<&'static [&'static str]> {
    Some(match op_name {
        "add" | "union" | "cut" | "sub" | "diff" | "intersect" => &["other", "at"],
        "bevel" => &["edges", "w", "width", "r", "radius", "segs", "segments"],
        "shell" => &["t", "thickness", "wall", "open_top"],
        "extrude" => &["faces", "dist", "d"],
        "inset" => &["faces", "amt", "amount", "depth"],
        "subsurf" | "subdiv" => &["levels", "level", "n", "crease"],
        "move" | "translate" | "rot" | "rotate" | "scale" | "align_z0" | "flat" => &[],
        "color" => &["alpha", "opacity", "a", "faces", "tag"],
        "align" => &["axis", "mode", "val", "to"],
        "on" | "place_on" => &["base", "gap"],
        "stick" => &["base", "dir", "sink"],
        "mat" | "material" => &[
            "name",
            "color",
            "metallic",
            "m",
            "roughness",
            "r",
            "alpha",
            "opacity",
            "a",
            "emissive",
            "emissive_strength",
            "transmission",
            "ior",
            "double_sided",
            "faces",
            "image",
            "tag",
            "preset",
            "clearcoat",
            "clearcoat_roughness",
            "sheen",
            "sheen_color",
            "sheen_roughness",
            "specular",
            "thickness",
            "attenuation_color",
            "attenuation_distance",
            "anisotropy",
            "anisotropy_rotation",
        ],
        "mirror" => &["axis", "union"],
        "pattern_linear" | "array" => &["count", "n", "step", "union"],
        "pattern_radial" | "radial" => &["count", "n", "r", "radius", "axis", "union"],
        "decimate" | "lod" => &["ratio", "faces", "target_faces"],
        "budget" => &["tris", "triangles"],
        "fur" => &["length", "count", "seed", "exclude"],
        "anim" => &["fps", "keys"],
        "rig" | "pose" => &[],
        "uv_box" => &["scale"],
        "paint" => &["preset", "pattern", "colors", "scale", "stretch", "warp", "grain", "bump", "seed", "res", "roughness", "metallic", "rough_var", "faces", "tag", "expr", "base"],
        "layer" => &["preset", "pattern", "colors", "mask", "opacity", "soft", "invert", "scale", "stretch", "warp", "grain", "bump", "seed", "roughness", "metallic", "rough_var", "expr", "image", "project", "center", "size", "up", "backfaces"],
        "blend" => &["k", "res", "cut", "tris"],
        "displace" => &["amp", "scale", "seed", "octaves", "expr", "subdiv", "max_edge"],
        "wrap" => &["radius", "r", "axis"],
        "ribs" => &["n", "depth", "z0", "z1", "axis", "width"],
        "rock" => &["r", "radius", "segs", "seed", "rough", "rot", "rotate", "at", "center", "z0"],
        "terrain" => &["sx", "sy", "height", "nx", "ny", "seed", "base", "rot", "rotate", "at", "center", "z0"],
        "limb" => &["points", "pts", "k", "res", "tris", "rot", "rotate", "at", "center", "z0"],
        "stairs" => &["width", "depth", "height", "steps", "rot", "rotate", "at", "center", "z0"],
        "smooth" => &["angle", "weighted"],
        "pivot" => &["mode", "at"],
        "solidify" => &["t", "thickness", "offset", "open_top"],
        "deform" => &["mode", "axis", "path", "corners", "angle", "factor", "subdivs"],
        "unwrap" | "uv" => &["angle", "margin"],
        "vcolor" | "bake_color" => &["color", "low", "high", "axis", "sun", "shadow", "ambient", "steps", "ao", "faces", "multiply"],
        "remesh" => &["voxel_size", "size"],
        "bisect" => &["normal", "offset", "clear_inner"],
        "group" => &["path", "name"],
        _ => return None,
    })
}

#[derive(Clone)]
struct MacroParam {
    name: String,
    default_range: Option<(usize, usize)>,
}

#[derive(Clone)]
struct MacroDef {
    params: Vec<MacroParam>,
    body_start: usize,
    body_end: usize,
}

struct Parser<'a> {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    depth: usize,
    stmts: usize,
    comp_steps: usize,
    macro_depth: usize,
    macro_calls: usize,
    scene: &'a mut Scene,
    vars: HashMap<String, Val>,
    macros: HashMap<String, MacroDef>,
    last_stmt_bare_selector: Option<(usize, String, String)>,
    pending_group: Option<String>,
    bool_read_depth: usize,
    consumed_reads: Vec<String>,
    refined_reads: Vec<String>,
    invariant_err: Option<crate::LangError>,
}

#[inline]
fn is_boolean_op(name: &str) -> bool {
    matches!(name, "add" | "union" | "cut" | "sub" | "diff" | "intersect")
}

/// Gather every mesh in a value that may be a mesh or a (nested) list of meshes.
fn collect_meshes(v: &Val, out: &mut Vec<Arc<PolyMesh>>, ctx: &str) -> Result<(), String> {
    match v {
        Val::Mesh(m) => out.push(Arc::clone(m)),
        Val::List(items) => {
            for item in items {
                collect_meshes(item, out, ctx)?;
            }
        }
        _ => return Err(format!("{ctx}: expected meshes")),
    }
    Ok(())
}

fn blend_shapes(add: Vec<Arc<PolyMesh>>, kw: &HashMap<String, Val>, op_id: u32, ctx: &str) -> Result<PolyMesh, String> {
    use viczx_sculpt_core::blend::Shape;
    let mut cut = Vec::new();
    if let Some(v) = kw.get("cut") {
        collect_meshes(v, &mut cut, ctx)?;
    }
    let k = kw.get("k").map(|v| v.as_num(ctx)).transpose()?.unwrap_or(0.1);
    let res = match kw.get("res") {
        Some(v) => whole_count(v.as_num(ctx)?, ctx)?,
        None => 72,
    };
    let add_shapes: Vec<Shape> = add.iter().map(|m| Shape::Mesh(m)).collect();
    let cut_shapes: Vec<Shape> = cut.iter().map(|m| Shape::Mesh(m)).collect();
    let m = viczx_sculpt_core::blend::blend(&add_shapes, &cut_shapes, k, res, op_id).map_err(|e| format!("{ctx}: {e}"))?;
    finish_skin(m, kw.get("tris"), op_id, ctx)
}

fn finish_skin(m: PolyMesh, tris: Option<&Val>, op_id: u32, ctx: &str) -> Result<PolyMesh, String> {
    let Some(v) = tris else { return Ok(m) };
    let tris = v.as_num(ctx)?.clamp(4.0, 5.0e6) as usize;
    viczx_sculpt_core::ps2::budget(&m, tris, op_id).map_err(|e| format!("{ctx}: {e}"))
}

/// Texture, roughness and metalness described by the arguments of `paint(...)` or `layer(...)`.
fn texture_from_args(pos: &[Val], kw: &HashMap<String, Val>, ctx: &str) -> Result<(viczx_sculpt_core::texture::Texture, f32, f32), String> {
    use viczx_sculpt_core::texture::{preset, Pattern, PRESET_NAMES};
    let name = kw.get("preset").or_else(|| pos.first()).map(|v| v.as_str(ctx)).transpose()?.unwrap_or("noise");
    let expr = kw.get("expr").map(|v| v.as_str(ctx)).transpose()?;
    let has_base = kw.get("preset").or_else(|| pos.first()).is_some() || kw.get("pattern").is_some();
    let (mut tex, mut roughness, mut metallic) = match preset(name) {
        Some(p) => p,
        None => match (Pattern::parse(name), preset("noise")) {
            (Some(pattern), Some((mut tex, r, m))) => {
                tex.pattern = pattern;
                (tex, r, m)
            }
            _ => {
                return Err(format!(
                    "{ctx}: unknown texture '{name}'. Presets: {PRESET_NAMES}. Patterns: {}",
                    Pattern::NAMES
                ))
            }
        },
    };
    let num = |key: &str| kw.get(key).map(|v| v.as_num(ctx)).transpose();
    if let Some(v) = kw.get("pattern") {
        let p = v.as_str(ctx)?;
        tex.pattern = Pattern::parse(p).ok_or(format!("{ctx}: unknown pattern '{p}' (use {})", Pattern::NAMES))?;
    }
    if let Some(v) = kw.get("colors") {
        let Val::List(items) = v else {
            return Err(format!("{ctx}: colors must be a list of (r, g, b)"));
        };
        if items.is_empty() {
            return Err(format!("{ctx}: colors must not be empty"));
        }
        tex.colors = items
            .iter()
            .map(|c| c.as_rgba(ctx).map(|c| [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)]))
            .collect::<Result<_, _>>()?;
    }
    if let Some(v) = num("scale")? {
        if v.is_nan() || v <= 0.0 {
            return Err(format!("{ctx}: scale must be positive"));
        }
        tex.scale = v;
    }
    if let Some(v) = kw.get("stretch") {
        let s = v.as_vec3(ctx)?;
        tex.stretch = [s.x, s.y, s.z];
    }
    if let Some(v) = num("warp")? {
        tex.warp = v;
    }
    if let Some(v) = num("grain")? {
        tex.grain = v.clamp(0.0, 1.0);
    }
    if let Some(v) = num("bump")? {
        tex.bump = v.max(0.0);
    }
    if let Some(v) = num("rough_var")? {
        tex.rough_var = v as f32;
    }
    if let Some(v) = num("seed")? {
        tex.seed = v.abs() as u64;
    }
    if let Some(v) = num("res")? {
        tex.res = v.clamp(64.0, 4096.0) as u32;
    }
    if let Some(v) = num("roughness")? {
        roughness = v.clamp(0.0, 1.0) as f32;
    }
    if let Some(v) = num("metallic")? {
        metallic = v.clamp(0.0, 1.0) as f32;
    }
    if let Some(src) = expr {
        if !has_base {
            // expression-only texture: a flat base that the expression paints over
            tex.pattern = Pattern::Solid;
            tex.colors = vec![[0.8, 0.8, 0.8]];
            tex.grain = 0.0;
            tex.warp = 0.0;
            tex.bump = 0.0;
            tex.rough_var = 0.0;
            roughness = 0.5;
            metallic = 0.0;
        }
        tex.set_expr(src).map_err(|e| format!("{ctx}: {e}"))?;
    }
    Ok((tex, roughness, metallic))
}

/// Picks the physical preset for a `mat`/`material` call. `material(...)` must name a preset unless it
/// also gives its own colour or settings (then an unknown name is a free name, as before); for
/// `mat(...)`, `preset=` must be a preset and a bare name only selects one when it matches exactly.
fn resolve_material_preset(
    op_name: &str,
    pos: &[Val],
    kw: &HashMap<String, Val>,
    ctx: &str,
) -> Result<Option<viczx_sculpt_core::Material>, String> {
    use viczx_sculpt_core::materials::{preset, preset_names, suggest};
    let explicit = kw.get("preset").map(|v| v.as_str(ctx)).transpose()?;
    let loose_name = pos.first().and_then(|v| v.as_str(ctx).ok());
    let kw_name = kw.get("name").and_then(|v| v.as_str(ctx).ok());
    let (candidate, strict) = if let Some(p) = explicit {
        (Some(p), true)
    } else if op_name == "material" {
        // `material` was an alias of `mat` before presets existed: a name that comes with its own
        // look (colour, metalness...) keeps working as a free name; a bare unknown name is an error.
        let own_look = pos.len() > 1
            || ["color", "metallic", "m", "roughness", "r", "alpha", "opacity", "emissive", "transmission"]
                .iter()
                .any(|k| kw.contains_key(*k));
        (loose_name.or(kw_name), !own_look)
    } else {
        (loose_name.or(kw_name), false)
    };
    let Some(candidate) = candidate else {
        return Ok(None);
    };
    match preset(candidate) {
        Some(m) => Ok(Some(m)),
        None if strict => {
            let hint = suggest(candidate).map(|s| format!("; did you mean '{s}'?")).unwrap_or_default();
            Err(format!(
                "{ctx}: unknown material preset '{candidate}'{hint} (available: {})",
                preset_names().join(", ")
            ))
        }
        None => Ok(None),
    }
}

/// Physical-material keywords shared by `material(...)`, `mat(...)` and `paint(base=...)`.
fn apply_material_extras(mat: &mut viczx_sculpt_core::Material, kw: &HashMap<String, Val>, ctx: &str) -> Result<(), String> {
    let num = |key: &str| -> Result<Option<f32>, String> {
        kw.get(key).map(|v| v.as_num(ctx).map(|x| x as f32)).transpose()
    };
    let unit = |x: f32| x.clamp(0.0, 1.0);
    if let Some(v) = num("clearcoat")? {
        mat.clearcoat = unit(v);
    }
    if let Some(v) = num("clearcoat_roughness")? {
        mat.clearcoat_roughness = unit(v);
    }
    // `sheen=s` is a grey sheen of strength s; `sheen_color=(r,g,b)` tints it.
    if let Some(v) = num("sheen")? {
        mat.sheen_color = [unit(v); 3];
    }
    if let Some(cv) = kw.get("sheen_color") {
        let v = cv.as_vec3(ctx)?;
        mat.sheen_color = [unit(v.x as f32), unit(v.y as f32), unit(v.z as f32)];
    }
    if let Some(v) = num("sheen_roughness")? {
        mat.sheen_roughness = unit(v);
    }
    if let Some(v) = num("specular")? {
        mat.specular = unit(v);
    }
    if let Some(v) = num("thickness")? {
        mat.thickness = v.max(0.0);
    }
    if let Some(v) = num("attenuation_distance")? {
        mat.attenuation_distance = v.max(0.0);
    }
    if let Some(cv) = kw.get("attenuation_color") {
        let v = cv.as_vec3(ctx)?;
        mat.attenuation_color = [unit(v.x as f32), unit(v.y as f32), unit(v.z as f32)];
    }
    if let Some(v) = num("anisotropy")? {
        mat.anisotropy = unit(v);
    }
    if let Some(v) = num("anisotropy_rotation")? {
        mat.anisotropy_rotation = v;
    }
    Ok(())
}

fn paint_mesh(mesh: &mut PolyMesh, pos: &[Val], kw: &HashMap<String, Val>, ctx: &str) -> Result<(), String> {
    let (tex, roughness, metallic) = texture_from_args(pos, kw, ctx)?;
    let name = kw.get("preset").or_else(|| pos.first()).map(|v| v.as_str(ctx)).transpose()?.unwrap_or("noise");
    let tag = kw.get("faces").or_else(|| kw.get("tag")).map(|v| v.as_str(ctx)).transpose()?;
    let avg = tex.average_color();
    // `base="frosted_plastic"` keeps the texture's colour but takes the preset's physical
    // response (transmission, clearcoat, sheen, ...); roughness and metallic still come from paint.
    let base = match kw.get("base").map(|v| v.as_str(ctx)).transpose()? {
        Some(b) => Some(viczx_sculpt_core::materials::preset(b).ok_or_else(|| {
            format!("{ctx}: unknown material preset '{b}' for base=")
        })?),
        None => None,
    };
    let material = match base {
        Some(b) => viczx_sculpt_core::Material {
            name: format!("{name}_{}", tex.seed),
            color: [avg[0], avg[1], avg[2], 1.0],
            metallic,
            roughness,
            texture: Some(Box::new(tex)),
            ..b
        },
        None => viczx_sculpt_core::Material {
            name: format!("{name}_{}", tex.seed),
            color: [avg[0], avg[1], avg[2], 1.0],
            metallic,
            roughness,
            texture: Some(Box::new(tex)),
            ..Default::default()
        },
    };
    mesh.assign_material(material, tag);
    Ok(())
}

/// `layer(name, mask=..., opacity=, soft=, invert=, ...)`: adds a layer over the most recently
/// painted material. The name and colour/pattern options are those of `paint(...)`.
fn layer_mesh(
    mesh: &mut PolyMesh,
    pos: &[Val],
    kw: &HashMap<String, Val>,
    ctx: &str,
    scene: &viczx_sculpt_core::Scene,
) -> Result<(), String> {
    use viczx_sculpt_core::texture::Layer;
    let Some(idx) = mesh.materials.iter().rposition(|m| m.texture.is_some()) else {
        return Err(format!("{ctx}: call paint(...) before layer(...)"));
    };
    let image_layer = pos.first().and_then(|v| v.as_str(ctx).ok()) == Some("image") || kw.contains_key("image");
    let (mut tex, _, _) = if image_layer {
        texture_from_args(&[], &HashMap::new(), ctx)?
    } else {
        texture_from_args(pos, kw, ctx)?
    };
    tex.layers.clear();
    let num = |key: &str| kw.get(key).map(|v| v.as_num(ctx)).transpose();
    let opacity = num("opacity")?.unwrap_or(1.0);
    // For image layers `soft` is the facing fade of the projection (default 0.2); the masks keep 0.05.
    let soft = num("soft")?.unwrap_or(if image_layer { 0.2 } else { 0.05 });
    if soft.is_nan() || soft < 0.0 {
        return Err(format!("{ctx}: soft must be zero or positive"));
    }
    let invert = kw.get("invert").map(|v| v.as_bool(ctx)).transpose()?.unwrap_or(false);
    let masks = match kw.get("mask") {
        Some(v) => parse_mask_value(v, ctx)?,
        None => Vec::new(),
    };
    let projection = if image_layer {
        Some(image_projection(mesh, kw, soft, scene, ctx)?)
    } else {
        None
    };
    let layer = Layer {
        tex,
        opacity: opacity.clamp(0.0, 1.0) as f32,
        roughness: num("roughness")?.map(|v| v.clamp(0.0, 1.0) as f32),
        metallic: num("metallic")?.map(|v| v.clamp(0.0, 1.0) as f32),
        masks,
        soft: if image_layer { 0.05 } else { soft },
        invert,
        projection,
    };
    if let Some(tex) = mesh.materials[idx].texture.as_mut() {
        tex.layers.push(layer);
    }
    Ok(())
}

/// The projected image of `layer("image", ...)`. The file goes through the scene's usual rules
/// (sandbox, allowed roots), so a missing or forbidden file is reported here.
fn image_projection(
    mesh: &PolyMesh,
    kw: &HashMap<String, Val>,
    soft: f64,
    scene: &viczx_sculpt_core::Scene,
    ctx: &str,
) -> Result<viczx_sculpt_core::texture::Projection, String> {
    use viczx_sculpt_core::texture::Projection;
    let path = kw
        .get("image")
        .ok_or_else(|| format!("{ctx}: layer(\"image\") needs image=\"file.png\""))?
        .as_str(ctx)?;
    let project = kw
        .get("project")
        .ok_or_else(|| format!("{ctx}: layer(\"image\") needs project=(dx, dy, dz), the direction the projector points"))?
        .as_vec3(ctx)?;
    let up = match kw.get("up") {
        Some(v) => v.as_vec3(ctx)?.to_array(),
        None => [0.0, 0.0, 1.0],
    };
    let center = match kw.get("center") {
        Some(v) => Some(v.as_vec3(ctx)?.to_array()),
        None => None,
    };
    let size = kw.get("size").map(|v| v.as_num(ctx)).transpose()?;
    let backfaces = kw.get("backfaces").map(|v| v.as_bool(ctx)).transpose()?.unwrap_or(false);
    let bytes = scene.load_asset_bytes(path).map_err(|e| format!("{ctx}: {e}"))?;
    let mut proj = Projection::new(path, bytes, project.to_array(), up).map_err(|e| format!("{ctx}: {e}"))?;
    proj.backfaces = backfaces;
    proj.soft = soft;
    proj.place(center, size, &mesh.verts).map_err(|e| format!("{ctx}: {e}"))?;
    Ok(proj)
}

/// A mask given as a name (`"up"`) or a tuple (`("sphere", (x, y, z), r)`), or a list of them.
fn parse_mask_value(v: &Val, ctx: &str) -> Result<Vec<viczx_sculpt_core::texture::Mask>, String> {
    match v {
        Val::Str(s) => Ok(vec![named_mask(s, &[], ctx)?]),
        Val::List(items) => match items.first() {
            Some(Val::Str(s)) => Ok(vec![named_mask(s, &items[1..], ctx)?]),
            _ => {
                let mut out = Vec::new();
                for it in items {
                    out.extend(parse_mask_value(it, ctx)?);
                }
                Ok(out)
            }
        },
        _ => Err(format!("{ctx}: mask must be a name like \"up\" or a tuple like (\"sphere\", (x, y, z), r)")),
    }
}

fn named_mask(name: &str, args: &[Val], ctx: &str) -> Result<viczx_sculpt_core::texture::Mask, String> {
    use viczx_sculpt_core::texture::Mask;
    let need = |i: usize| args.get(i).ok_or_else(|| format!("{ctx}: mask '{name}' is missing an argument"));
    let num = |i: usize| need(i)?.as_num(ctx);
    let v3 = |i: usize| -> Result<[f64; 3], String> {
        let v = need(i)?.as_vec3(ctx)?;
        Ok([v.x, v.y, v.z])
    };
    let positive = |x: f64| if x > 0.0 { Ok(x) } else { Err(format!("{ctx}: mask '{name}' needs a positive size")) };
    Ok(match name {
        "up" => Mask::Up,
        "down" => Mask::Down,
        "side" => Mask::Side,
        "cavity" => Mask::Cavity,
        "edges" => Mask::Edges,
        "dir" => {
            let d = v3(0)?;
            if d.iter().all(|c| *c == 0.0) {
                return Err(format!("{ctx}: mask 'dir' needs a non-zero direction"));
            }
            Mask::Dir(d)
        }
        "height" => Mask::Height(num(0)?, num(1)?),
        "sphere" => Mask::Sphere(v3(0)?, positive(num(1)?)?),
        "box" => Mask::Boxed(v3(0)?, v3(1)?),
        "noise" => Mask::Noise(if args.is_empty() { 0.3 } else { positive(num(0)?)? }),
        other => {
            return Err(format!(
                "{ctx}: unknown mask '{other}' (use up, down, side, dir, height, sphere, box, cavity, edges, noise)"
            ))
        }
    })
}

#[inline]
fn is_inplace_refinement_op(name: &str) -> bool {
    matches!(
        name,
        "bevel"
            | "shell"
            | "extrude"
            | "inset"
            | "subsurf"
            | "subdiv"
            | "mat"
            | "material"
            | "color"
            | "decimate"
            | "lod"
            | "smooth"
            | "flat"
            | "solidify"
            | "deform"
            | "unwrap"
            | "uv"
            | "paint"
            | "layer"
            | "blend"
            | "remesh"
            | "bisect"
    )
}

impl<'a> Parser<'a> {
    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            return Err(format!("line {}: expression nesting exceeds limit ({MAX_PARSE_DEPTH})", self.line()));
        }
        Ok(())
    }
    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }
    fn line(&self) -> usize {
        self.toks[self.pos].1
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].0.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }
    fn expect(&mut self, expected: &Tok) -> Result<(), String> {
        if self.peek() == expected {
            self.bump();
            Ok(())
        } else {
            Err(format!("line {}: expected {}, got {}", self.line(), expected.describe(), self.peek().describe()))
        }
    }

    fn run(&mut self) -> Result<(), String> {
        while !matches!(self.peek(), Tok::Eof) {
            while matches!(self.peek(), Tok::Newline) {
                self.bump();
            }
            if matches!(self.peek(), Tok::Eof) {
                break;
            }
            self.stmts += 1;
            let max_stmts = self.scene.max_statements;
            if max_stmts > 0 && self.stmts > max_stmts {
                return Err(format!("script exceeds maximum statement limit ({max_stmts})"));
            }
            self.parse_stmt()?;
            if !matches!(self.peek(), Tok::Newline | Tok::Eof) {
                return Err(format!(
                    "line {}: unexpected {} after end of statement (one statement per line, or separate with ';')",
                    self.line(),
                    self.peek().describe()
                ));
            }
            while matches!(self.peek(), Tok::Newline) {
                self.bump();
            }
        }
        if let Some((line, name, sel)) = self.last_stmt_bare_selector.take() {
            let fallback = self.scene.last_part_name().unwrap_or("none").to_string();
            if self.scene.strict_manifold {
                return Err(format!(
                    "line {line}: '{name} = {sel}' evaluates to selector keyword '{sel}', not a part (no part '{name}' was created; export would fall back to '{fallback}')"
                ));
            }
            self.scene.push_warning(format!(
                "line {line}: '{name} = {sel}' evaluates to selector keyword '{sel}', not a part; exporting '{fallback}'"
            ));
        }
        Ok(())
    }

    fn map_scene_err(&mut self, ctx: &str, err: viczx_sculpt_core::SceneError) -> String {
        let typed = crate::LangError::from_scene(ctx, err);
        let msg = typed.to_string();
        if typed.is_invariant_violation() {
            self.invariant_err = Some(typed);
        }
        msg
    }

    fn parse_stmt(&mut self) -> Result<(), String> {
        let stmt_line = self.line();
        self.last_stmt_bare_selector = None;
        self.pending_group = None;
        self.consumed_reads.clear();
        self.refined_reads.clear();
        // Check `def name(p1, p2=default) = expr`
        if matches!(self.peek(), Tok::Ident(s) if s == "def")
            && !matches!(self.toks.get(self.pos + 1).map(|t| &t.0), Some(Tok::Eq))
        {
            return self.parse_def_stmt();
        }
        // Check `ID = expr`
        if let Tok::Ident(name) = self.peek().clone() {
            if self.pos + 1 < self.toks.len() && matches!(self.toks[self.pos + 1].0, Tok::Eq) {
                if is_reserved_constant(&name) {
                    return Err(format!(
                        "line {stmt_line}: cannot assign to built-in constant '{name}'"
                    ));
                }
                self.bump(); // ident
                self.bump(); // '='
                let rhs_start = self.pos;
                let (val, val_certs) = self.parse_pipe_certified()?;
                let rhs_end = self.pos;
                if rhs_end == rhs_start + 1 {
                    if let Tok::Ident(ref rhs_id) = self.toks[rhs_start].0 {
                        if is_bare_selector_kw(rhs_id)
                            && matches!(&val, Val::Str(s) if s == rhs_id)
                        {
                            self.last_stmt_bare_selector =
                                Some((stmt_line, name.clone(), rhs_id.clone()));
                        }
                    }
                }
                let stored_val = match val {
                    Val::Mesh(mut m) => {
                        if !name.starts_with('_') {
                            let ctx = format!("line {stmt_line}");
                            self.scene
                                .set_part_certified(name.clone(), Arc::unwrap_or_clone(m), val_certs)
                                .map_err(|e| self.map_scene_err(&ctx, e))?;
                            if let Some(grp) = self.pending_group.take() {
                                self.scene
                                    .set_part_group(&name, grp)
                                    .map_err(|e| self.map_scene_err(&ctx, e))?;
                            }
                            for consumed in std::mem::take(&mut self.consumed_reads) {
                                if consumed != name {
                                    self.scene.mark_consumed_operand(&consumed);
                                }
                            }
                            let dst_bb = self.scene.get_part(&name).ok().map(|p| p.aabb());
                            for refined in std::mem::take(&mut self.refined_reads) {
                                if refined != name {
                                    if let (Some(dbb), Ok(src)) = (dst_bb, self.scene.get_part(&refined)) {
                                        if dbb.is_valid() && src.aabb().overlaps(&dbb, 0.0) {
                                            self.scene.mark_consumed_operand(&refined);
                                        }
                                    }
                                }
                            }
                            // Keep Parser::vars synced with the winding-corrected mesh stored in Scene.
                            Val::Mesh(Arc::clone(
                                self.scene
                                    .get_part(&name)
                                    .map_err(|e| format!("line {stmt_line}: {e}"))?,
                            ))
                        } else {
                            if let Some((si, mf)) = val_certs {
                                if let Some(inner) = Arc::get_mut(&mut m) {
                                    inner.add_certificates(si, mf);
                                }
                            }
                            Val::Mesh(m)
                        }
                    }
                    Val::Num(n) => {
                        if !name.starts_with('_') && n.is_finite() {
                            self.scene.set_scalar(name.clone(), n);
                        }
                        Val::Num(n)
                    }
                    other => other,
                };
                self.vars.insert(name, stored_val);
                return Ok(());
            }
        }
        let (val, val_certs) = self.parse_pipe_certified()?;
        let pending_consumed = std::mem::take(&mut self.consumed_reads);
        let pending_refined = std::mem::take(&mut self.refined_reads);
        // If a standalone expression evaluates to a mesh and scene has no parts yet, keep it as "result"
        if let Val::Mesh(m) = val {
            if self.scene.part_names().is_empty() {
                let ctx = format!("line {stmt_line}");
                self.scene
                    .set_part_certified("result", Arc::unwrap_or_clone(m), val_certs)
                    .map_err(|e| self.map_scene_err(&ctx, e))?;
                for consumed in pending_consumed {
                    if consumed != "result" {
                        self.scene.mark_consumed_operand(&consumed);
                    }
                }
                let dst_bb = self.scene.get_part("result").ok().map(|p| p.aabb());
                for refined in pending_refined {
                    if refined != "result" {
                        if let (Some(dbb), Ok(src)) = (dst_bb, self.scene.get_part(&refined)) {
                            if dbb.is_valid() && src.aabb().overlaps(&dbb, 0.0) {
                                self.scene.mark_consumed_operand(&refined);
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn parse_def_stmt(&mut self) -> Result<(), String> {
        let def_line = self.line();
        self.bump(); // 'def'
        let macro_name = match self.bump() {
            Tok::Ident(s) => s,
            other => {
                return Err(format!(
                    "line {def_line}: expected macro name after 'def', got {}",
                    other.describe()
                ))
            }
        };
        if is_builtin_name(&macro_name) {
            return Err(format!("line {def_line}: cannot redefine built-in '{macro_name}'"));
        }
        self.expect(&Tok::LParen)?;
        let mut params: Vec<MacroParam> = Vec::new();
        let mut seen_default = false;
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            let p_line = self.line();
            let pname = match self.bump() {
                Tok::Ident(s) => s,
                other => {
                    return Err(format!(
                        "line {p_line}: expected parameter name in macro '{macro_name}', got {}",
                        other.describe()
                    ))
                }
            };
            if params.iter().any(|p| p.name == pname) {
                return Err(format!(
                    "line {p_line}: duplicate parameter '{pname}' in macro '{macro_name}'"
                ));
            }
            let default_range = if matches!(self.peek(), Tok::Eq) {
                self.bump(); // '='
                let d_start = self.pos;
                let mut p_depth = 0usize;
                let mut b_depth = 0usize;
                while !matches!(self.peek(), Tok::Eof) {
                    if p_depth == 0 && b_depth == 0 && matches!(self.peek(), Tok::Comma | Tok::RParen) {
                        break;
                    }
                    match self.peek() {
                        Tok::LParen => p_depth += 1,
                        Tok::RParen => p_depth = p_depth.saturating_sub(1),
                        Tok::LBracket => b_depth += 1,
                        Tok::RBracket => b_depth = b_depth.saturating_sub(1),
                        _ => {}
                    }
                    self.bump();
                }
                let d_end = self.pos;
                if d_start == d_end {
                    return Err(format!(
                        "line {p_line}: missing default expression for parameter '{pname}' in macro '{macro_name}'"
                    ));
                }
                seen_default = true;
                Some((d_start, d_end))
            } else {
                if seen_default {
                    return Err(format!(
                        "line {p_line}: non-default parameter '{pname}' follows default parameter in macro '{macro_name}'"
                    ));
                }
                None
            };
            params.push(MacroParam {
                name: pname,
                default_range,
            });
            if matches!(self.peek(), Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        self.expect(&Tok::Eq)?;
        let body_start = self.pos;
        let mut p_depth = 0usize;
        let mut b_depth = 0usize;
        while !matches!(self.peek(), Tok::Newline | Tok::Eof) {
            match self.peek() {
                Tok::LParen => p_depth += 1,
                Tok::RParen => {
                    if p_depth == 0 {
                        return Err(format!("line {}: unmatched ')' in macro '{macro_name}'", self.line()));
                    }
                    p_depth -= 1;
                }
                Tok::LBracket => b_depth += 1,
                Tok::RBracket => {
                    if b_depth == 0 {
                        return Err(format!("line {}: unmatched ']' in macro '{macro_name}'", self.line()));
                    }
                    b_depth -= 1;
                }
                _ => {}
            }
            self.bump();
        }
        if p_depth != 0 || b_depth != 0 {
            return Err(format!("line {def_line}: unclosed delimiter in macro '{macro_name}'"));
        }
        let body_end = self.pos;
        if body_start == body_end {
            return Err(format!("line {def_line}: macro '{macro_name}' requires a body expression after '='"));
        }
        self.macros.insert(
            macro_name,
            MacroDef {
                params,
                body_start,
                body_end,
            },
        );
        Ok(())
    }

    fn parse_pipe(&mut self) -> Result<Val, String> {
        let (mut val, certs) = self.parse_pipe_certified()?;
        if let (Val::Mesh(ref mut m), Some((si, mf))) = (&mut val, certs) {
            if let Some(inner) = Arc::get_mut(m) {
                inner.add_certificates(si, mf);
            }
        }
        Ok(val)
    }

    fn parse_pipe_certified(&mut self) -> Result<(Val, Option<(bool, bool)>), String> {
        self.enter()?;
        let res = (|| {
            let head_start = self.pos;
            let mut cur = self.parse_add()?;
            let head_ident = if self.pos == head_start + 1 {
                if let Tok::Ident(ref id) = self.toks[head_start].0 {
                    Some(id.clone())
                } else {
                    None
                }
            } else {
                None
            };
            let mut used_bool_op = false;
            let mut used_refine_op = false;
            let mut pipe_certs: Option<(bool, bool)> = None;
            let mut first_pipe = true;
            while matches!(self.peek(), Tok::Pipe) {
                self.bump();
                let line = self.line();
                let op_name = match self.bump() {
                    Tok::Ident(s) => s,
                    other => return Err(format!("line {line}: expected op name after '|', got {}", other.describe())),
                };
                let is_bool = is_boolean_op(&op_name);
                if is_inplace_refinement_op(&op_name) {
                    used_refine_op = true;
                }
                if is_bool {
                    self.bool_read_depth += 1;
                }
                let args_res = self.parse_call_args();
                if is_bool {
                    self.bool_read_depth = self.bool_read_depth.saturating_sub(1);
                    used_bool_op = true;
                }
                let (pos_args, kw_args) = args_res?;
                let base = self.mesh_or_union(cur, &format!("line {line}: pipe into '{op_name}'"))?;
                let in_certs = if first_pipe {
                    head_ident
                        .as_deref()
                        .and_then(|id| self.scene.part_certificates_for_arc(id, &base))
                } else {
                    pipe_certs
                };
                first_pipe = false;
                let (next_mesh, next_certs) =
                    self.apply_pipe_op_certified(base, in_certs, &op_name, pos_args, kw_args, line)?;
                pipe_certs = next_certs;
                cur = Val::Mesh(Arc::new(next_mesh));
            }
            if let Some(id) = head_ident {
                if self.scene.get_part(&id).is_ok() {
                    if used_bool_op {
                        self.consumed_reads.push(id);
                    } else if used_refine_op {
                        self.refined_reads.push(id);
                    }
                }
            }
            Ok((cur, pipe_certs))
        })();
        self.leave();
        res
    }

    fn parse_add(&mut self) -> Result<Val, String> {
        let mut lhs = self.parse_mul()?;
        while matches!(self.peek(), Tok::Plus | Tok::Minus) {
            let line = self.line();
            let op = self.bump();
            let rhs = self.parse_mul()?;
            let ctx = format!("line {line}: arithmetic");
            let a = lhs.as_num(&ctx)?;
            let b = rhs.as_num(&ctx)?;
            let r = if op == Tok::Plus { a + b } else { a - b };
            lhs = Val::Num(check_finite(r, &ctx)?);
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Val, String> {
        let mut lhs = self.parse_unary()?;
        while matches!(self.peek(), Tok::Star | Tok::Slash | Tok::Percent) {
            let line = self.line();
            let op = self.bump();
            let rhs = self.parse_unary()?;
            let ctx = format!("line {line}: arithmetic");
            let a = lhs.as_num(&ctx)?;
            let b = rhs.as_num(&ctx)?;
            let r = match op {
                Tok::Star => a * b,
                Tok::Slash => a / b,
                _ => floored_rem(a, b).ok_or_else(|| format!("{ctx}: '%' by zero"))?,
            };
            lhs = Val::Num(check_finite(r, &ctx)?);
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Val, String> {
        self.enter()?;
        let res = if matches!(self.peek(), Tok::Minus) {
            let line = self.line();
            self.bump();
            let v = self.parse_unary()?;
            Ok(Val::Num(-v.as_num(&format!("line {line}: unary '-'"))?))
        } else if matches!(self.peek(), Tok::Plus) {
            self.bump();
            self.parse_unary()
        } else {
            self.parse_indexed()
        };
        self.leave();
        res
    }

    /// An atom followed by any number of `[i]` lookups (negative counts from the end).
    fn parse_indexed(&mut self) -> Result<Val, String> {
        let mut v = self.parse_atom()?;
        while matches!(self.peek(), Tok::LBracket) && self.toks[self.pos].1 == self.toks[self.pos.saturating_sub(1)].1 {
            let line = self.line();
            self.bump();
            let i = self.parse_pipe()?.as_num(&format!("line {line}: index"))?;
            self.expect(&Tok::RBracket)?;
            let Val::List(items) = v else {
                return Err(format!("line {line}: only lists and tuples can be indexed"));
            };
            let n = items.len() as i64;
            let k = whole_int(i, &format!("line {line}: index"))?;
            let k = if k < 0 { k + n } else { k };
            if k < 0 || k >= n {
                return Err(format!("line {line}: index {i} out of range for a list of {n}"));
            }
            v = items[k as usize].clone();
        }
        Ok(v)
    }

    fn parse_atom(&mut self) -> Result<Val, String> {
        let line = self.line();
        match self.bump() {
            Tok::Num(n) => Ok(Val::Num(n)),
            Tok::Str(s) => Ok(Val::Str(s)),
            Tok::LParen => {
                if matches!(self.peek(), Tok::RParen) {
                    self.bump();
                    return Ok(Val::List(Vec::new()));
                }
                let first = self.parse_pipe()?;
                if matches!(self.peek(), Tok::Comma) {
                    let mut items = vec![first];
                    while matches!(self.peek(), Tok::Comma) {
                        self.bump();
                        if matches!(self.peek(), Tok::RParen) {
                            break;
                        }
                        items.push(self.parse_pipe()?);
                    }
                    self.expect(&Tok::RParen)?;
                    Ok(Val::List(items))
                } else {
                    self.expect(&Tok::RParen)?;
                    Ok(first)
                }
            }
            Tok::LBracket => {
                if let Some(for_pos) = self.find_list_comp_for() {
                    return self.parse_list_comp(self.pos, for_pos, line);
                }
                let mut items = Vec::new();
                while !matches!(self.peek(), Tok::RBracket | Tok::Eof) {
                    items.push(self.parse_pipe()?);
                    if matches!(self.peek(), Tok::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(&Tok::RBracket)?;
                Ok(Val::List(items))
            }
            Tok::Ident(id) => {
                if matches!(self.peek(), Tok::LParen) {
                    let is_bool = is_boolean_op(&id);
                    if is_bool {
                        self.bool_read_depth += 1;
                    }
                    let args_res = self.parse_call_args_named();
                    if is_bool {
                        self.bool_read_depth = self.bool_read_depth.saturating_sub(1);
                    }
                    let (pos_args, kw_args, arg_names) = args_res?;
                    if is_inplace_refinement_op(&id) {
                        if let Some(Some(src_name)) = arg_names.pos.first() {
                            if self.scene.get_part(src_name).is_ok() {
                                self.refined_reads.push(src_name.clone());
                            }
                        }
                    }
                    return self.eval_call(&id, pos_args, kw_args, &arg_names, line);
                }
                match id.as_str() {
                    "true" | "True" => Ok(Val::Bool(true)),
                    "false" | "False" => Ok(Val::Bool(false)),
                    "pi" | "PI" => Ok(Val::Num(PI)),
                    _ => {
                        if let Some(v) = self.vars.get(&id) {
                            if self.bool_read_depth > 0 && self.scene.get_part(&id).is_ok() {
                                self.consumed_reads.push(id.clone());
                            }
                            Ok(v.clone())
                        } else if let Ok(m) = self.scene.get_part(&id) {
                            if self.bool_read_depth > 0 {
                                self.consumed_reads.push(id.clone());
                            }
                            Ok(Val::Mesh(Arc::clone(m)))
                        } else if is_bare_selector_kw(id.as_str()) {
                            Ok(Val::Str(id))
                        } else {
                            let mut candidates: Vec<String> = self.vars.keys().cloned().collect();
                            for p in self.scene.part_names() {
                                if !self.vars.contains_key(&p) {
                                    candidates.push(p);
                                }
                            }
                            let lower = id.to_lowercase();
                            let best = candidates
                                .iter()
                                .map(|k| (edit_distance(&lower, &k.to_lowercase()), k.as_str()))
                                .min();
                            let hint = match best {
                                Some((d, k)) if d <= 2.max(id.len() / 3) => format!(" (did you mean '{k}'?)"),
                                _ => String::new(),
                            };
                            Err(format!("line {line}: unknown identifier '{id}'{hint}"))
                        }
                    }
                }
            }
            other => Err(format!("line {line}: unexpected {}", other.describe())),
        }
    }

    /// Look ahead from just after `[` for a top-level `for` keyword before any depth-0 `,` or `]`.
    fn find_list_comp_for(&self) -> Option<usize> {
        let mut k = self.pos;
        let mut p_depth = 0usize;
        let mut b_depth = 0usize;
        while k < self.toks.len() {
            match &self.toks[k].0 {
                Tok::Eof => return None,
                Tok::LParen => p_depth += 1,
                Tok::RParen => p_depth = p_depth.saturating_sub(1),
                Tok::LBracket => b_depth += 1,
                Tok::RBracket => {
                    if b_depth == 0 && p_depth == 0 {
                        return None;
                    }
                    b_depth = b_depth.saturating_sub(1);
                }
                Tok::Comma if p_depth == 0 && b_depth == 0 => return None,
                Tok::Ident(s) if p_depth == 0 && b_depth == 0 && s == "for" => return Some(k),
                _ => {}
            }
            k += 1;
        }
        None
    }

    fn parse_list_comp(&mut self, body_start: usize, for_pos: usize, line: usize) -> Result<Val, String> {
        let ctx = format!("line {line}: list comprehension");
        if body_start == for_pos {
            return Err(format!("{ctx}: missing expression before 'for'"));
        }
        self.pos = for_pos + 1; // past 'for'
        // loop target: `i`, `a, b` or `(a, b)` (a tuple is unpacked from each item)
        let parens = matches!(self.peek(), Tok::LParen);
        if parens {
            self.bump();
        }
        let mut names: Vec<String> = Vec::new();
        loop {
            match self.bump() {
                Tok::Ident(s) if !matches!(s.as_str(), "for" | "in" | "def") => names.push(s),
                other => {
                    return Err(format!("{ctx}: expected loop variable name after 'for', got {}", other.describe()))
                }
            }
            if matches!(self.peek(), Tok::Comma) {
                self.bump();
                continue;
            }
            break;
        }
        if parens {
            self.expect(&Tok::RParen)?;
        }
        let var_name = names.join(", ");
        match self.bump() {
            Tok::Ident(ref s) if s == "in" => {}
            other => return Err(format!("{ctx}: expected 'in' after '{var_name}', got {}", other.describe())),
        }
        let items: Vec<Val> = if matches!(self.peek(), Tok::Ident(s) if s == "range")
            && matches!(self.toks.get(self.pos + 1).map(|t| &t.0), Some(Tok::LParen))
        {
            self.bump();
            let (r_pos, r_kw) = self.parse_call_args()?;
            if !r_kw.is_empty() {
                return Err(format!("{ctx}: range() accepts positional arguments only"));
            }
            let (start, stop, step) = match r_pos.len() {
                1 => (0i64, whole_int(r_pos[0].as_num(&ctx)?, &ctx)?, 1i64),
                2 => (whole_int(r_pos[0].as_num(&ctx)?, &ctx)?, whole_int(r_pos[1].as_num(&ctx)?, &ctx)?, 1i64),
                3 => (
                    whole_int(r_pos[0].as_num(&ctx)?, &ctx)?,
                    whole_int(r_pos[1].as_num(&ctx)?, &ctx)?,
                    whole_int(r_pos[2].as_num(&ctx)?, &ctx)?,
                ),
                n => return Err(format!("{ctx}: range() takes 1 to 3 arguments, got {n}")),
            };
            if step == 0 {
                return Err(format!("{ctx}: range() step must not be 0"));
            }
            let count_i64: i64 = if step > 0 {
                if stop <= start { 0 } else { (stop - start + step - 1) / step }
            } else if stop >= start {
                0
            } else {
                (start - stop + (-step) - 1) / (-step)
            };
            if count_i64 as usize > MAX_COMP_ITERS {
                return Err(format!("{ctx}: range count ({count_i64}) exceeds limit ({MAX_COMP_ITERS})"));
            }
            (0..count_i64).map(|i| Val::Num((start + i * step) as f64)).collect()
        } else {
            match self.parse_pipe()? {
                Val::List(v) => v,
                _ => return Err(format!("{ctx}: 'in' needs range(...) or a list")),
            }
        };
        if items.len() > MAX_COMP_ITERS {
            return Err(format!("{ctx}: list length ({}) exceeds limit ({MAX_COMP_ITERS})", items.len()));
        }
        self.expect(&Tok::RBracket)?;
        let after_bracket = self.pos;
        let count = items.len();

        let prev_vars: Vec<(String, Option<Val>)> = names.iter().map(|n| (n.clone(), self.vars.get(n).cloned())).collect();
        let eval_res: Result<Vec<Val>, String> = (|| {
            let mut out = Vec::with_capacity(count);
            for item in &items {
                self.comp_steps += 1;
                if self.comp_steps > MAX_TOTAL_COMP_STEPS {
                    return Err(format!(
                        "{ctx}: total list comprehension iterations exceed limit ({MAX_TOTAL_COMP_STEPS})"
                    ));
                }
                if names.len() == 1 {
                    self.vars.insert(names[0].clone(), item.clone());
                } else {
                    match item {
                        Val::List(parts) if parts.len() == names.len() => {
                            for (n, v) in names.iter().zip(parts) {
                                self.vars.insert(n.clone(), v.clone());
                            }
                        }
                        _ => return Err(format!("{ctx}: each item must be a tuple of {} values for '{var_name}'", names.len())),
                    }
                }
                self.pos = body_start;
                let item = self.parse_pipe()?;
                if self.pos != for_pos {
                    return Err(format!(
                        "line {}: unexpected {} before 'for' in list comprehension",
                        self.line(),
                        self.peek().describe()
                    ));
                }
                out.push(item);
            }
            Ok(out)
        })();

        for (n, prev) in prev_vars {
            match prev {
                Some(v) => {
                    self.vars.insert(n, v);
                }
                None => {
                    self.vars.remove(&n);
                }
            }
        }
        self.pos = after_bracket;
        Ok(Val::List(eval_res?))
    }

    fn eval_macro_call(
        &mut self,
        name: &str,
        mdef: MacroDef,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<Val, String> {
        let ctx = format!("line {line}: {name}()");
        if self.macro_depth >= MAX_MACRO_DEPTH {
            return Err(format!("{ctx}: macro call depth exceeds limit ({MAX_MACRO_DEPTH})"));
        }
        self.macro_calls += 1;
        if self.macro_calls > MAX_MACRO_CALLS {
            return Err(format!("{ctx}: total macro calls exceed limit ({MAX_MACRO_CALLS})"));
        }
        if pos.len() > mdef.params.len() {
            return Err(format!(
                "{ctx}: takes at most {} positional argument(s), got {}",
                mdef.params.len(),
                pos.len()
            ));
        }
        let param_names: Vec<&str> = mdef.params.iter().map(|p| p.name.as_str()).collect();
        check_allowed_kwargs(&kw, &param_names, &ctx)?;
        for (i, p) in mdef.params.iter().enumerate() {
            if i < pos.len() && kw.contains_key(&p.name) {
                return Err(format!(
                    "{ctx}: parameter '{}' passed both positionally and by keyword",
                    p.name
                ));
            }
        }

        let saved_pos = self.pos;
        self.macro_depth += 1;
        let mut shadowed: Vec<(String, Option<Val>)> = Vec::with_capacity(mdef.params.len());

        let result: Result<Val, String> = (|| {
            for (i, param) in mdef.params.iter().enumerate() {
                let val = if i < pos.len() {
                    pos[i].clone()
                } else if let Some(v) = kw.get(&param.name) {
                    v.clone()
                } else if let Some((d_start, d_end)) = param.default_range {
                    self.pos = d_start;
                    let v = self.parse_pipe()?;
                    if self.pos != d_end {
                        return Err(format!(
                            "line {}: unexpected {} in default value for parameter '{}'",
                            self.line(),
                            self.peek().describe(),
                            param.name
                        ));
                    }
                    v
                } else {
                    return Err(format!("{ctx}: missing required argument '{}'", param.name));
                };
                let old = self.vars.insert(param.name.clone(), val);
                shadowed.push((param.name.clone(), old));
            }
            self.pos = mdef.body_start;
            let val = self.parse_pipe()?;
            if self.pos != mdef.body_end {
                return Err(format!(
                    "line {}: unexpected {} in body of macro '{name}'",
                    self.line(),
                    self.peek().describe()
                ));
            }
            Ok(val)
        })();

        for (pname, old) in shadowed.into_iter().rev() {
            match old {
                Some(v) => {
                    self.vars.insert(pname, v);
                }
                None => {
                    self.vars.remove(&pname);
                }
            }
        }
        self.pos = saved_pos;
        self.macro_depth = self.macro_depth.saturating_sub(1);
        result
    }

    fn parse_call_args(&mut self) -> Result<(Vec<Val>, HashMap<String, Val>), String> {
        let (pos, kw, _) = self.parse_call_args_named()?;
        Ok((pos, kw))
    }

    fn parse_call_args_named(&mut self) -> Result<ParsedCallArgs, String> {
        self.expect(&Tok::LParen)?;
        let mut pos_args = Vec::new();
        let mut kw_args = HashMap::new();
        let mut names = ArgNames::default();
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            if let Tok::Ident(k) = self.peek().clone() {
                if self.pos + 1 < self.toks.len() && matches!(self.toks[self.pos + 1].0, Tok::Eq) {
                    if kw_args.contains_key(&k) {
                        return Err(format!(
                            "line {}: duplicate keyword argument '{k}'",
                            self.line()
                        ));
                    }
                    self.bump();
                    self.bump();
                    let arg_start = self.pos;
                    let v = self.parse_pipe()?;
                    if self.pos == arg_start + 1 {
                        if let Tok::Ident(ref id) = self.toks[arg_start].0 {
                            names.kw.insert(k.clone(), id.clone());
                        }
                    }
                    kw_args.insert(k, v);
                } else {
                    let arg_start = self.pos;
                    let v = self.parse_pipe()?;
                    let arg_name = if self.pos == arg_start + 1 {
                        if let Tok::Ident(ref id) = self.toks[arg_start].0 {
                            Some(id.clone())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    pos_args.push(v);
                    names.pos.push(arg_name);
                }
            } else {
                let arg_start = self.pos;
                let v = self.parse_pipe()?;
                let arg_name = if self.pos == arg_start + 1 {
                    if let Tok::Ident(ref id) = self.toks[arg_start].0 {
                        Some(id.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                pos_args.push(v);
                names.pos.push(arg_name);
            }
            if matches!(self.peek(), Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok((pos_args, kw_args, names))
    }

    fn eval_call(
        &mut self,
        name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        arg_names: &ArgNames,
        line: usize,
    ) -> Result<Val, String> {
        self.eval_call_inner(name, pos, kw, arg_names, line)
            .map_err(|err| attach_topic_usage_hint(name, err))
    }

    fn eval_call_inner(
        &mut self,
        name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        arg_names: &ArgNames,
        line: usize,
    ) -> Result<Val, String> {
        if let Some(mdef) = self.macros.get(name).cloned() {
            return self.eval_macro_call(name, mdef, pos, kw, line);
        }
        let ctx = format!("line {line}: {name}()");
        if let Some(allowed) = allowed_call_kwargs(name) {
            check_allowed_kwargs(&kw, allowed, &ctx)?;
        }
        check_positional_count(pos.len(), max_call_positional(name), allowed_call_kwargs(name), &ctx)?;
        let get_num_any = |idx: usize, keys: &[&str], def: Option<f64>| -> Result<f64, String> {
            for &k in keys {
                if let Some(v) = kw.get(k) {
                    return v.as_num(&ctx);
                }
            }
            if idx < pos.len() {
                pos[idx].as_num(&ctx)
            } else if let Some(d) = def {
                Ok(d)
            } else {
                Err(format!("{ctx}: missing argument '{}' (pos {idx})", keys[0]))
            }
        };
        let get_num = |idx: usize, key: &str, def: Option<f64>| -> Result<f64, String> {
            get_num_any(idx, &[key], def)
        };

        // Math helpers & spatial inspection queries
        match name {
            "len" => {
                return match pos.first() {
                    Some(Val::List(v)) => Ok(Val::Num(v.len() as f64)),
                    Some(Val::Str(t)) => Ok(Val::Num(t.chars().count() as f64)),
                    _ => Err(format!("{ctx}: len() needs a list or string")),
                }
            }
            "smooth_profile" => {
                let pts = kw.get("points").or_else(|| kw.get("pts")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: smooth_profile needs a point list"))?.as_vec2_list(&ctx)?;
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(8.0))?, &ctx)?;
                let closed = kw.get("closed").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                let out = viczx_sculpt_core::curves::smooth_profile(&pts, segs, closed).map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::List(out.into_iter().map(|(x, y)| Val::List(vec![Val::Num(x), Val::Num(y)])).collect()));
            }
            "offset2d" => {
                let pts = kw.get("points").or_else(|| kw.get("pts")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: offset2d needs a point list"))?.as_vec2_list(&ctx)?;
                let d = kw.get("d").or_else(|| kw.get("offset")).or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: offset2d needs a distance"))?.as_num(&ctx)?;
                let out = viczx_sculpt_core::curves::offset_polygon_2d(&pts, d).map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::List(out.into_iter().map(|(x, y)| Val::List(vec![Val::Num(x), Val::Num(y)])).collect()));
            }
            "sqrt" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.sqrt(), "sqrt")?)),
            "sin" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.sin(), "sin")?)),
            "cos" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.cos(), "cos")?)),
            "tan" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.tan(), "tan")?)),
            "asin" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.asin(), "asin")?)),
            "acos" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.acos(), "acos")?)),
            "atan" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.atan(), "atan")?)),
            "atan2" => {
                let y = get_num(0, "y", None)?;
                let x = get_num(1, "x", None)?;
                return Ok(Val::Num(check_finite(y.atan2(x), "atan2")?));
            }
            "abs" => return Ok(Val::Num(get_num(0, "x", None)?.abs())),
            "deg" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.to_degrees(), "deg")?)),
            "rad" => return Ok(Val::Num(get_num(0, "x", None)?.to_radians())),
            "floor" | "ceil" | "round" => {
                let x = get_num(0, "x", None)?;
                let r = match name {
                    "floor" => x.floor(),
                    "ceil" => x.ceil(),
                    _ => x.round(),
                };
                return finite_result(r, &ctx);
            }
            "min" | "max" => {
                if pos.len() < 2 {
                    return Err(format!("{ctx}: takes at least 2 positional arguments, got {}", pos.len()));
                }
                let mut acc = if name == "min" { f64::INFINITY } else { f64::NEG_INFINITY };
                for v in &pos {
                    let x = v.as_num(&ctx)?;
                    acc = if name == "min" { acc.min(x) } else { acc.max(x) };
                }
                return finite_result(acc, &ctx);
            }
            "clamp" => {
                let x = get_num(0, "x", None)?;
                let lo = get_num(1, "lo", None)?;
                let hi = get_num(2, "hi", None)?;
                if lo > hi {
                    return Err(format!("{ctx}: lo ({lo}) must not be greater than hi ({hi})"));
                }
                // max/min rather than f64::clamp, which panics on a NaN bound.
                return finite_result(x.max(lo).min(hi), &ctx);
            }
            "pow" => {
                let base = get_num(0, "base", None)?;
                let exp = get_num(1, "exp", None)?;
                return finite_result(base.powf(exp), &ctx);
            }
            "rand" => {
                let i = rand_arg(get_num(0, "i", None)?, "i", &ctx)?;
                let seed = rand_arg(get_num(1, "seed", Some(0.0))?, "seed", &ctx)?;
                return Ok(Val::Num(seeded_rand(i, seed)));
            }
            "bezier" => {
                let ctrl = kw.get("points").or_else(|| kw.get("pts")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing control points"))?.as_vec3_list(&ctx)?;
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(24.0))?, &ctx)?;
                warn_if_clamped(self.scene, "bezier", "segs", segs, 4, 128);
                let pts = viczx_sculpt_core::curves::eval_bezier_3d(&ctrl, segs).map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::List(pts.into_iter().map(|p| Val::List(vec![Val::Num(p.x), Val::Num(p.y), Val::Num(p.z)])).collect()));
            }
            "nurbs" | "bspline" => {
                let ctrl = kw.get("points").or_else(|| kw.get("pts")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing control points"))?.as_vec3_list(&ctx)?;
                let degree = whole_count(get_num_any(1, &["degree", "deg"], Some(3.0))?, &ctx)?;
                let segs = whole_count(get_num_any(2, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "nurbs", "segs", segs, 4, 128);
                let weights: Option<Vec<f64>> = kw.get("weights").map(|v| match v {
                    Val::List(items) => items.iter().map(|it| it.as_num(&ctx)).collect::<Result<Vec<_>, _>>(),
                    _ => Err(format!("{ctx}: weights must be list of numbers")),
                }).transpose()?;
                let pts = viczx_sculpt_core::curves::eval_nurbs_3d(&ctrl, weights.as_deref(), degree, segs)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::List(pts.into_iter().map(|p| Val::List(vec![Val::Num(p.x), Val::Num(p.y), Val::Num(p.z)])).collect()));
            }
            "clearance" => {
                let (ma, a_name) = if let Some(v) = pos.first() {
                    (v.as_mesh(&ctx)?, arg_names.pos.first().and_then(|o| o.as_deref()).unwrap_or("a"))
                } else if let Some(v) = kw.get("a") {
                    (v.as_mesh(&ctx)?, arg_names.kw.get("a").map(String::as_str).unwrap_or("a"))
                } else {
                    return Err(format!("{ctx}: missing part a"));
                };
                let (mb, b_name) = if let Some(v) = pos.get(1) {
                    (v.as_mesh(&ctx)?, arg_names.pos.get(1).and_then(|o| o.as_deref()).unwrap_or("b"))
                } else if let Some(v) = kw.get("b") {
                    (v.as_mesh(&ctx)?, arg_names.kw.get("b").map(String::as_str).unwrap_or("b"))
                } else {
                    return Err(format!("{ctx}: missing part b"));
                };
                let rep = viczx_sculpt_core::spatial::clearance(&ma, &mb);
                self.scene.push_note(rep.summary(a_name, b_name));
                return Ok(Val::Num(rep.min_distance));
            }
            "section" => {
                let (m, part_name) = if let Some(v) = pos.first() {
                    (v.as_mesh(&ctx)?, arg_names.pos.first().and_then(|o| o.as_deref()).unwrap_or("part"))
                } else if let Some(v) = kw.get("part") {
                    (v.as_mesh(&ctx)?, arg_names.kw.get("part").map(String::as_str).unwrap_or("part"))
                } else if let Some(v) = kw.get("p") {
                    (v.as_mesh(&ctx)?, arg_names.kw.get("p").map(String::as_str).unwrap_or("part"))
                } else {
                    return Err(format!("{ctx}: missing part"));
                };
                let z = get_num(1, "z", Some(0.0))?;
                let rep = viczx_sculpt_core::spatial::section_z(&m, z);
                self.scene.push_note(rep.summary(part_name));
                return Ok(Val::Num(rep.area));
            }
            "features" | "facts" => {
                let (val, part_name) = if let Some(v) = pos.first() {
                    (v, arg_names.pos.first().and_then(|o| o.as_deref()))
                } else if let Some(v) = kw.get("part") {
                    (v, arg_names.kw.get("part").map(String::as_str))
                } else if let Some(v) = kw.get("p") {
                    (v, arg_names.kw.get("p").map(String::as_str))
                } else {
                    return Err(format!("{ctx}: missing part"));
                };
                if let Some(name) = part_name {
                    if let Ok((_, rep)) = self.scene.features(Some(name)) {
                        let count = (rep.planes.len() + rep.cylinders.len()) as f64;
                        let summary = rep.summary(name, self.scene.unit);
                        self.scene.push_note(summary);
                        return Ok(Val::Num(count));
                    }
                }
                let m = val.as_mesh(&ctx)?;
                let rep = viczx_sculpt_core::features::extract_features(&m);
                let count = (rep.planes.len() + rep.cylinders.len()) as f64;
                self.scene.push_note(rep.summary(part_name.unwrap_or("part"), self.scene.unit));
                return Ok(Val::Num(count));
            }
            "checkpoint" => {
                let tag = pos.first().or_else(|| kw.get("name")).or_else(|| kw.get("tag")).ok_or(format!("{ctx}: missing tag"))?.as_str(&ctx)?;
                self.scene.checkpoint(tag);
                return Ok(Val::Bool(true));
            }
            "rollback" => {
                let tag = pos.first().or_else(|| kw.get("name")).or_else(|| kw.get("tag")).ok_or(format!("{ctx}: missing tag"))?.as_str(&ctx)?;
                self.scene.rollback(tag).map_err(|e| format!("{ctx}: {e}"))?;
                self.vars.clear();
                for (k, &v) in self.scene.scalars() {
                    self.vars.insert(k.clone(), Val::Num(v));
                }
                return Ok(Val::Bool(true));
            }
            "allow" => {
                let kind = pos.first().ok_or(format!("{ctx}: missing kind ({})", viczx_sculpt_core::scene::ALLOW_KINDS))?.as_str(&ctx)?;
                if kind != "all" && !viczx_sculpt_core::scene::ALLOW_KINDS.split(", ").any(|k| k == kind) && !matches!(kind, "touch" | "seated") {
                    return Err(format!("{ctx}: unknown kind '{kind}' (use {})", viczx_sculpt_core::scene::ALLOW_KINDS));
                }
                let a = pos.get(1).ok_or(format!("{ctx}: missing part name or pattern"))?.as_str(&ctx)?.to_string();
                let b = pos.get(2).map(|v| v.as_str(&ctx).map(str::to_string)).transpose()?;
                self.scene.allowances.push((kind.to_string(), a, b));
                return Ok(Val::Bool(true));
            }
            "camera" => {
                let vec_kw = |key: &str, default: [f64; 3]| -> Result<[f64; 3], String> {
                    match kw.get(key) {
                        Some(v) => {
                            let p = v.as_vec3(&ctx)?;
                            Ok([p.x, p.y, p.z])
                        }
                        None => Ok(default),
                    }
                };
                let at = vec_kw("at", [0.0, -10.0, 5.0])?;
                let look = vec_kw("look", [0.0, 0.0, 0.0])?;
                let fov = kw.get("fov").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(50.0);
                if !(fov > 0.0 && fov < 180.0) {
                    return Err(format!("{ctx}: fov must be in (0, 180) degrees"));
                }
                self.scene.camera = Some(Box::new(viczx_sculpt_core::scene::SceneCamera { at, look, fov_deg: fov }));
                return Ok(Val::Bool(true));
            }
            "light" => {
                let kind = pos.first().or_else(|| kw.get("kind")).ok_or(format!("{ctx}: missing kind (sun, point, spot)"))?.as_str(&ctx)?;
                if !matches!(kind, "sun" | "point" | "spot") {
                    return Err(format!("{ctx}: unknown light kind '{kind}' (use sun, point, spot)"));
                }
                let vec_kw = |key: &str, default: [f64; 3]| -> Result<[f64; 3], String> {
                    match kw.get(key) {
                        Some(v) => {
                            let p = v.as_vec3(&ctx)?;
                            Ok([p.x, p.y, p.z])
                        }
                        None => Ok(default),
                    }
                };
                let at = vec_kw("at", [0.0, 0.0, 5.0])?;
                let look = vec_kw("look", [0.0, 0.0, 0.0])?;
                let color = vec_kw("color", [1.0, 1.0, 1.0])?;
                // Blender units: sun strength, point/spot watts; export converts to glTF lux/candela
                let default_intensity = if kind == "sun" { 3.0 } else { 500.0 };
                let intensity = kw.get("intensity").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(default_intensity).max(0.0);
                let angle_deg = kw.get("angle").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(45.0);
                self.scene.lights.push(viczx_sculpt_core::scene::SceneLight {
                    kind: kind.to_string(),
                    at,
                    look,
                    color: color.map(|c| c.clamp(0.0, 1.0)),
                    intensity,
                    angle_deg,
                });
                return Ok(Val::Bool(true));
            }
            "units" | "unit" => {
                let name = pos.first().or_else(|| kw.get("unit")).or_else(|| kw.get("name")).ok_or(format!("{ctx}: missing unit name (m, cm, mm, um, in, ft)"))?.as_str(&ctx)?;
                self.scene.unit = viczx_sculpt_core::Unit::parse(name).map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::Bool(true));
            }
            "undo" => {
                self.scene.undo().map_err(|e| format!("{ctx}: {e}"))?;
                self.vars.clear();
                for (k, &v) in self.scene.scalars() {
                    self.vars.insert(k.clone(), Val::Num(v));
                }
                return Ok(Val::Bool(true));
            }
            "del" | "remove" => {
                let target = pos
                    .first()
                    .or_else(|| kw.get("name"))
                    .or_else(|| kw.get("tag"))
                    .ok_or(format!("{ctx}: missing part name"))?
                    .as_str(&ctx)?;
                self.scene.remove_part(target).map_err(|e| format!("{ctx}: {e}"))?;
                self.vars.remove(target);
                return Ok(Val::Bool(true));
            }
            // Scene-wide glTF export defaults: `pivot("base")`, `smooth(50)`, `flat()` (no mesh argument).
            "pivot" | "smooth" | "flat" if !matches!(pos.first(), Some(Val::Mesh(_))) => {
                match name {
                    "pivot" => {
                        let v = pos
                            .first()
                            .or_else(|| kw.get("mode"))
                            .ok_or(format!("{ctx}: missing pivot mode (\"origin\", \"center\", \"base\")"))?;
                        if kw.contains_key("at") || matches!(v, Val::List(_)) {
                            return Err(format!("{ctx}: a point pivot applies to one part: `part | pivot((x, y, z))`"));
                        }
                        self.scene.export_settings.pivot =
                            viczx_sculpt_core::Pivot::parse(v.as_str(&ctx)?).map_err(|e| format!("{ctx}: {e}"))?;
                    }
                    "smooth" => {
                        if kw.contains_key("weighted") || pos.len() > 1 {
                            return Err(format!("{ctx}: the scene default takes only an angle; use `part | smooth(angle, weighted)` per part"));
                        }
                        let angle = kw
                            .get("angle")
                            .or_else(|| pos.first())
                            .map(|v| v.as_num(&ctx))
                            .transpose()?
                            .unwrap_or(viczx_sculpt_core::mesh::DEFAULT_SMOOTH_ANGLE_DEG);
                        self.scene.export_settings.smooth_deg = Some(angle.clamp(0.0, 180.0));
                    }
                    // Bare `flat()`: parts are flat-shaded unless they call `smooth()` themselves.
                    _ => self.scene.export_settings.smooth_deg = Some(0.0),
                }
                return Ok(Val::Bool(true));
            }
            "group" => {
                let path = pos
                    .first()
                    .or_else(|| kw.get("path"))
                    .or_else(|| kw.get("name"))
                    .ok_or(format!("{ctx}: missing group path (e.g. group(\"pavilion/drum\", [\"a\", \"b\"]))"))?
                    .as_str(&ctx)?
                    .to_string();
                let parts_val = kw
                    .get("parts")
                    .or_else(|| kw.get("children"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing parts list (e.g. [\"a\", \"b\"])"))?;
                let mut count = 0usize;
                match parts_val {
                    Val::Str(s) => {
                        self.scene.set_part_group(s, &path).map_err(|e| format!("{ctx}: {e}"))?;
                        count += 1;
                    }
                    Val::List(items) => {
                        for it in items {
                            let pname = it.as_str(&ctx)?;
                            self.scene.set_part_group(pname, &path).map_err(|e| format!("{ctx}: {e}"))?;
                            count += 1;
                        }
                    }
                    _ => return Err(format!("{ctx}: parts must be a part name string or list of part name strings")),
                }
                return Ok(Val::Num(count as f64));
            }
            "inst" | "instance" => {
                let proto = kw
                    .get("part")
                    .or_else(|| kw.get("mesh"))
                    .or_else(|| kw.get("proto"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing prototype mesh"))?
                    .as_mesh(&ctx)?;
                let at_val = kw
                    .get("at")
                    .or_else(|| kw.get("pos"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing at=(x,y,z) or at=[(x,y,z), ...]"))?;
                let positions: Vec<Vec3> = if let Ok(v) = at_val.as_vec3(&ctx) {
                    vec![v]
                } else {
                    at_val.as_vec3_list(&ctx)?
                };
                let n = positions.len();
                if n == 0 {
                    return Err(format!("{ctx}: at list must not be empty"));
                }
                let rots: Vec<Vec3> = if let Some(rv) = kw.get("rot").or_else(|| kw.get("rotate")).or_else(|| pos.get(2)) {
                    if let Ok(v) = rv.as_vec3(&ctx) {
                        vec![v; n]
                    } else {
                        let list = rv.as_vec3_list(&ctx)?;
                        if list.len() == 1 {
                            vec![list[0]; n]
                        } else if list.len() == n {
                            list
                        } else {
                            return Err(format!("{ctx}: rot list length ({}) must match at length ({n})", list.len()));
                        }
                    }
                } else {
                    vec![Vec3::ZERO; n]
                };
                let parse_scale_item = |v: &Val| -> Result<Vec3, String> {
                    if let Ok(s) = v.as_num(&ctx) {
                        if !s.is_finite() || s <= 1e-9 {
                            return Err(format!("{ctx}: scale must be positive (got {s})"));
                        }
                        Ok(Vec3::splat(s))
                    } else {
                        let sv = v.as_vec3(&ctx)?;
                        if sv.x <= 1e-9 || sv.y <= 1e-9 || sv.z <= 1e-9 {
                            return Err(format!("{ctx}: scale components must be positive"));
                        }
                        Ok(sv)
                    }
                };
                let scales: Vec<Vec3> = if let Some(sv) = kw.get("scale").or_else(|| pos.get(3)) {
                    if let Ok(one) = parse_scale_item(sv) {
                        vec![one; n]
                    } else if let Val::List(items) = sv {
                        let mut out = Vec::with_capacity(items.len());
                        for it in items {
                            out.push(parse_scale_item(it)?);
                        }
                        if out.len() == 1 {
                            vec![out[0]; n]
                        } else if out.len() == n {
                            out
                        } else {
                            return Err(format!("{ctx}: scale list length ({}) must match at length ({n})", out.len()));
                        }
                    } else {
                        return Err(format!("{ctx}: invalid scale value"));
                    }
                } else {
                    vec![Vec3::new(1.0, 1.0, 1.0); n]
                };
                let grp = kw
                    .get("group")
                    .or_else(|| kw.get("parent"))
                    .map(|v| v.as_str(&ctx).map(str::to_string))
                    .transpose()?;
                let default_name = arg_names
                    .pos
                    .first()
                    .and_then(|o| o.as_deref())
                    .or_else(|| arg_names.kw.get("part").map(String::as_str))
                    .or_else(|| arg_names.kw.get("proto").map(String::as_str))
                    .map(|s| s.trim_start_matches('_'))
                    .filter(|s| !s.is_empty())
                    .unwrap_or("inst");
                let inst_name = kw
                    .get("name")
                    .map(|v| v.as_str(&ctx))
                    .transpose()?
                    .unwrap_or(default_name)
                    .to_string();
                let transforms: Vec<viczx_sculpt_core::instancing::Trs> = (0..n)
                    .map(|i| {
                        viczx_sculpt_core::instancing::Trs::from_translation_rot_deg_scale(
                            positions[i],
                            rots[i],
                            scales[i],
                        )
                    })
                    .collect();
                let added = self
                    .scene
                    .add_instances(inst_name, proto, transforms, grp)
                    .map_err(|e| self.map_scene_err(&ctx, e))?;
                return Ok(Val::Num(added as f64));
            }
            // Functional call equivalents of pipeline ops: e.g. cut(base, cyl(...)), bevel(nut, top_rim, 0.1)
            "add" | "union" | "cut" | "sub" | "diff" | "intersect" | "bevel" | "shell"
            | "extrude" | "inset" | "subsurf" | "subdiv" | "move" | "translate" | "rot"
            | "rotate" | "scale" | "align_z0" | "align" | "on" | "place_on" | "stick" | "mirror"
            | "pattern_linear" | "pattern_radial" | "array" | "radial"
            | "mat" | "material" | "color"
            | "decimate" | "lod" | "smooth" | "flat" | "solidify" | "deform"
            | "unwrap" | "uv" | "vcolor" | "bake_color" | "remesh" | "bisect" | "pivot"
            | "displace" | "budget" | "uv_box" | "paint" | "layer" | "hull" | "wrap" | "ribs" => {
                if pos.is_empty() {
                    return Err(format!("{ctx}: requires target mesh as first argument (or use `mesh | {name}(...)`)"));
                }
                let mut rest = pos;
                let first = rest.remove(0);
                let was_list = matches!(first, Val::List(_));
                let base = self.mesh_or_union(first, &ctx)?;
                // `union([a, b, c])` / `add([a, b, c])`: the list is the whole operation.
                if was_list && rest.is_empty() && kw.is_empty() && matches!(name, "add" | "union") {
                    return Ok(Val::Mesh(base));
                }
                let out = self.apply_pipe_op(base, name, rest, kw, line)?;
                return Ok(Val::Mesh(Arc::new(out)));
            }
            _ => {}
        }

        let op_id = self.scene.next_op();
        let mut mesh = match name {
            "blend" => {
                let mut shapes = Vec::new();
                for v in &pos {
                    collect_meshes(v, &mut shapes, &ctx)?;
                }
                blend_shapes(shapes, &kw, op_id, &ctx)?
            }
            "limb" => {
                let points = kw.get("points").or_else(|| kw.get("pts")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing points [(x, y, z, radius), ...]"))?;
                let Val::List(items) = points else {
                    return Err(format!("{ctx}: points must be a list of (x, y, z, radius)"));
                };
                let mut chain = Vec::new();
                for item in items {
                    match item {
                        Val::List(c) if c.len() == 4 => chain.push((
                            Vec3::new(c[0].as_num(&ctx)?, c[1].as_num(&ctx)?, c[2].as_num(&ctx)?),
                            c[3].as_num(&ctx)?,
                        )),
                        _ => return Err(format!("{ctx}: each point must be (x, y, z, radius)")),
                    }
                }
                let k = get_num_any(1, &["k"], Some(0.0))?;
                let res = whole_count(get_num_any(2, &["res"], Some(72.0))?, &ctx)?;
                let shapes = [viczx_sculpt_core::blend::Shape::Limb(&chain)];
                let m = viczx_sculpt_core::blend::blend(&shapes, &[], k, res, op_id).map_err(|e| format!("{ctx}: {e}"))?;
                finish_skin(m, kw.get("tris"), op_id, &ctx)?
            }
            "box" => {
                let sx = get_num_any(0, &["sx", "x", "w", "width"], None)?;
                let sy = get_num_any(1, &["sy", "y", "d", "depth"], Some(sx))?;
                let sz = get_num_any(2, &["sz", "z", "h", "height"], Some(sy))?;
                if !sx.is_finite() || !sy.is_finite() || !sz.is_finite() || sx <= 1e-9 || sy <= 1e-9 || sz <= 1e-9 {
                    return Err(format!("{ctx}: box requires positive dimensions (sx={sx}, sy={sy}, sz={sz})"));
                }
                viczx_sculpt_core::primitives::make_box(sx, sy, sz, op_id)
            }
            "plane" => {
                let sx = get_num_any(0, &["sx", "x", "w", "width"], None)?;
                let sy = get_num_any(1, &["sy", "y", "d", "depth"], Some(sx))?;
                let nx = whole_count(get_num_any(2, &["nx"], Some(1.0))?, &ctx)?;
                let ny = whole_count(get_num_any(3, &["ny"], Some(1.0))?, &ctx)?;
                viczx_sculpt_core::primitives::make_plane(sx, sy, nx, ny, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "cyl" | "cylinder" | "prism" => {
                let r = get_num_any(0, &["r", "radius"], None)?;
                let h = get_num_any(1, &["h", "height", "len", "length"], None)?;
                if !r.is_finite() || !h.is_finite() || r <= 1e-9 || h <= 1e-9 {
                    return Err(format!("{ctx}: cyl requires positive radius and height (r={r}, h={h})"));
                }
                let segs = whole_count(get_num_any(2, &["segs", "segments", "sides"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "cyl", "segs", segs, 3, 128);
                let mut m = viczx_sculpt_core::primitives::make_cylinder(r, h, segs, op_id);
                orient_along_axis(&mut m, kw.get("axis").or_else(|| pos.get(3)), &ctx)?;
                m
            }
            "cone" | "frustum" => {
                let r0 = get_num_any(0, &["r0", "r_bot", "r_bottom"], None)?;
                let r1 = get_num_any(1, &["r1", "r_top"], None)?;
                let h = get_num_any(2, &["h", "height"], None)?;
                if !h.is_finite() || h <= 1e-9 || !r0.is_finite() || !r1.is_finite() || r0 < 0.0 || r1 < 0.0 || r0.max(r1) <= 1e-9 {
                    return Err(format!("{ctx}: cone requires positive height and at least one positive radius (r0={r0}, r1={r1}, h={h})"));
                }
                let segs = whole_count(get_num_any(3, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "cone", "segs", segs, 3, 128);
                let mut m = viczx_sculpt_core::primitives::make_cone(r0, r1, h, segs, op_id);
                orient_along_axis(&mut m, kw.get("axis"), &ctx)?;
                m
            }
            "column" | "arch" | "wall" | "roof" => match name {
                "column" => {
                    let r = get_num_any(0, &["r", "radius"], None)?;
                    let h = get_num_any(1, &["h", "height"], None)?;
                    let flutes = whole_count(get_num_any(2, &["flutes"], Some(0.0))?, &ctx)?;
                    let base = kw.get("base").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(true);
                    viczx_sculpt_core::archkit::column(r, h, flutes, base, op_id).map_err(|e| format!("{ctx}: {e}"))?
                }
                "arch" => {
                    let w = get_num_any(0, &["w", "width"], None)?;
                    let h = get_num_any(1, &["h", "height"], None)?;
                    let depth = get_num_any(2, &["depth", "d"], None)?;
                    let thick = get_num_any(3, &["thick", "t"], None)?;
                    viczx_sculpt_core::archkit::arch(w, h, depth, thick, op_id).map_err(|e| format!("{ctx}: {e}"))?
                }
                "wall" => {
                    let w = get_num_any(0, &["w", "width"], None)?;
                    let h = get_num_any(1, &["h", "height"], None)?;
                    let t = get_num_any(2, &["t", "thick", "thickness"], None)?;
                    let mut openings = Vec::new();
                    if let Some(v) = kw.get("openings") {
                        let Val::List(items) = v else {
                            return Err(format!("{ctx}: openings must be a list of (x, z, w, h) tuples"));
                        };
                        for item in items {
                            let Val::List(q) = item else {
                                return Err(format!("{ctx}: each opening is (x, z, w, h)"));
                            };
                            if q.len() != 4 {
                                return Err(format!("{ctx}: each opening is (x, z, w, h)"));
                            }
                            openings.push((q[0].as_num(&ctx)?, q[1].as_num(&ctx)?, q[2].as_num(&ctx)?, q[3].as_num(&ctx)?));
                        }
                    }
                    viczx_sculpt_core::archkit::wall(w, h, t, &openings, op_id).map_err(|e| format!("{ctx}: {e}"))?
                }
                _ => {
                    let w = get_num_any(0, &["w", "width"], None)?;
                    let d = get_num_any(1, &["d", "depth"], None)?;
                    let h = get_num_any(2, &["h", "height"], None)?;
                    let style = match kw.get("style").or_else(|| pos.get(3)) {
                        Some(v) => v.as_str(&ctx)?.to_string(),
                        None => "gable".to_string(),
                    };
                    viczx_sculpt_core::archkit::roof(w, d, h, &style, op_id).map_err(|e| format!("{ctx}: {e}"))?
                }
            },
            "scatter" => {
                let item = pos.first().or_else(|| kw.get("item")).ok_or(format!("{ctx}: scatter needs an item part"))?.as_mesh(&ctx)?;
                let target = kw.get("on").or_else(|| pos.get(1)).ok_or(format!("{ctx}: scatter needs on=<target part>"))?.as_mesh(&ctx)?;
                let n = whole_count(get_num_any(usize::MAX, &["n"], Some(50.0))?, &ctx)?;
                let seed = get_num_any(usize::MAX, &["seed"], Some(1.0))?.abs() as u64;
                let align = kw.get("align").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(true);
                let lo = get_num_any(usize::MAX, &["scale_min"], Some(1.0))?;
                let hi = get_num_any(usize::MAX, &["scale_max"], Some(lo))?;
                let mask = match kw.get("mask") {
                    Some(v) => v.as_str(&ctx)?.to_string(),
                    None => "any".to_string(),
                };
                let o = viczx_sculpt_core::scatter::ScatterOpts { n, seed, align, scale: (lo, hi), mask: &mask };
                viczx_sculpt_core::scatter::scatter(&item, &target, &o, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "human" => {
                let height = get_num_any(0, &["height"], Some(1.7))?;
                let build = match kw.get("build").or_else(|| pos.get(1)) {
                    Some(v) => v.as_str(&ctx)?.to_string(),
                    None => "average".to_string(),
                };
                let pose = match kw.get("pose").or_else(|| pos.get(2)) {
                    Some(v) => v.as_str(&ctx)?.to_string(),
                    None => "stand".to_string(),
                };
                viczx_sculpt_core::human::human(height, &build, &pose, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "creature" => {
                let species = kw
                    .get("species")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: creature() needs a species, e.g. creature(\"cat\")"))?
                    .as_str(&ctx)?
                    .to_string();
                let pose = kw.get("pose").map(|v| v.as_str(&ctx).map(str::to_string)).transpose()?;
                let coat = kw.get("coat").map(|v| v.as_str(&ctx).map(str::to_string)).transpose()?;
                let size = kw.get("size").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(1.0);
                let seed = kw.get("seed").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0).abs() as u64;
                let tris = kw.get("tris").map(|v| v.as_num(&ctx).map(|t| t.clamp(4.0, 5.0e6) as usize)).transpose()?;
                let rig = kw.get("rig").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                let mut colors = Vec::new();
                if let Some(v) = kw.get("colors") {
                    let Val::List(items) = v else {
                        return Err(format!("{ctx}: colors must be a list of (r, g, b) tuples"));
                    };
                    for item in items {
                        let c = item.as_vec3(&ctx)?;
                        colors.push([c.x as f32, c.y as f32, c.z as f32]);
                    }
                }
                let spec = viczx_sculpt_core::creature::CreatureSpec {
                    species: &species,
                    pose: pose.as_deref().unwrap_or("sitting"),
                    size,
                    coat: coat.as_deref(),
                    colors,
                    seed,
                    tris,
                    rig,
                };
                viczx_sculpt_core::creature::creature(&spec, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "rock" => {
                let r = get_num_any(0, &["r", "radius"], None)?;
                let segs = whole_count(get_num_any(1, &["segs"], Some(10.0))?, &ctx)?;
                let seed = get_num_any(2, &["seed"], Some(0.0))?;
                let rough = get_num_any(3, &["rough"], Some(0.35))?;
                viczx_sculpt_core::ps2::make_rock(r, segs, seed.abs() as u64, rough, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "terrain" => {
                let sx = get_num_any(0, &["sx"], None)?;
                let sy = get_num_any(1, &["sy"], Some(sx))?;
                let height = get_num_any(2, &["height"], Some(sx / 10.0))?;
                let nx = whole_count(get_num_any(3, &["nx"], Some(32.0))?, &ctx)?;
                let ny = whole_count(get_num_any(4, &["ny"], Some(32.0))?, &ctx)?;
                let seed = get_num_any(5, &["seed"], Some(0.0))?;
                let base = get_num_any(6, &["base"], Some(1.0))?;
                viczx_sculpt_core::ps2::make_terrain(sx, sy, height, nx, ny, seed.abs() as u64, base, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "stairs" => {
                let width = get_num_any(0, &["width"], None)?;
                let depth = get_num_any(1, &["depth"], None)?;
                let height = get_num_any(2, &["height"], None)?;
                let steps = whole_count(get_num_any(3, &["steps"], Some(8.0))?, &ctx)?;
                viczx_sculpt_core::ps2::make_stairs(width, depth, height, steps, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "sphere" => {
                let r = get_num_any(0, &["r", "radius"], None)?;
                if !r.is_finite() || r <= 1e-9 {
                    return Err(format!("{ctx}: sphere requires positive radius (r={r})"));
                }
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "sphere", "segs", segs, 4, 96);
                // rings= sets the latitude bands explicitly, so a low-poly ball
                // (e.g. segs=6, rings=4) is possible; the default keeps at least 12.
                let rings = match kw.get("rings") {
                    Some(v) => {
                        let n = whole_count(v.as_num(&ctx)?, &ctx)?;
                        warn_if_clamped(self.scene, "sphere", "rings", n, 3, 48);
                        n
                    }
                    None => (segs / 2).max(12),
                };
                viczx_sculpt_core::primitives::make_sphere(r, segs, rings, op_id)
            }
            "torus" => {
                let maj = get_num_any(0, &["R", "major"], None)?;
                let min = get_num_any(1, &["r", "minor"], None)?;
                if !maj.is_finite() || !min.is_finite() || maj <= 1e-9 || min <= 1e-9 {
                    return Err(format!("{ctx}: torus requires positive major and minor radii (R={maj}, r={min})"));
                }
                let segs = whole_count(get_num_any(2, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "torus", "segs", segs, 3, 96);
                // rings= sets the tube's cross-section segments explicitly, so a
                // low-poly ring (e.g. segs=8, rings=4) is possible; the default keeps at least 12.
                let rings = match kw.get("rings") {
                    Some(v) => {
                        let n = whole_count(v.as_num(&ctx)?, &ctx)?;
                        warn_if_clamped(self.scene, "torus", "rings", n, 3, 48);
                        n
                    }
                    None => (segs / 2).max(12),
                };
                viczx_sculpt_core::primitives::make_torus(maj, min, segs, rings, op_id)
            }
            "revolve" => {
                let prof_val = kw
                    .get("profile")
                    .or_else(|| kw.get("points"))
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing profile list"))?;
                let prof = prof_val.as_vec2_list(&ctx)?;
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "revolve", "segs", segs, 3, 128);
                viczx_sculpt_core::primitives::make_revolve(&prof, segs, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "rings" => {
                let rows_val = kw.get("rows").or_else(|| pos.first()).ok_or(format!("{ctx}: rings needs rows [(z, rx, ry), ...]"))?;
                let n_default = kw.get("n").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(2.0);
                let rows = parse_ring_rows(rows_val, n_default, &ctx)?;
                let segs = whole_count(kw.get("segs").or_else(|| kw.get("segments")).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(48.0), &ctx)?;
                let smooth = whole_count(kw.get("smooth").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0), &ctx)?;
                let flag = |key: &str, def: bool| -> Result<bool, String> {
                    kw.get(key).map(|v| v.as_bool(&ctx)).transpose().map(|o| o.unwrap_or(def))
                };
                let opts = viczx_sculpt_core::shaping::RingsOpts {
                    segs,
                    cap: flag("cap", true)?,
                    round_caps: flag("round_caps", false)?,
                    smooth,
                    ox: kw.get("x").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0),
                    oy: kw.get("y").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0),
                };
                viczx_sculpt_core::shaping::make_rings(&rows, &opts, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "arc_tube" => {
                let center = if let Some(v) = kw.get("center").or_else(|| kw.get("at")).or_else(|| pos.first()) {
                    v.as_vec3(&ctx)?
                } else {
                    Vec3::ZERO
                };
                let rx = get_num_any(1, &["rx", "r_x"], None)?;
                let rz = get_num_any(2, &["rz", "r_z"], Some(rx))?;
                let start = get_num_any(3, &["start", "start_deg", "a0"], Some(-90.0))?;
                let end = get_num_any(4, &["end", "end_deg", "a1"], Some(90.0))?;
                let r = get_num_any(5, &["r", "tube_r", "radius"], Some(0.08))?;
                let segs = whole_count(get_num_any(6, &["segs", "segments", "arc_segs"], Some(16.0))?, &ctx)?;
                warn_if_clamped(self.scene, "arc_tube", "segs", segs, 4, 128);
                viczx_sculpt_core::primitives::make_arc_tube(center, rx, rz, start, end, r, segs, 12, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "tube" => {
                let pts = kw
                    .get("points")
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing points"))?
                    .as_vec3_list(&ctx)?;
                let r = get_num_any(1, &["r", "radius"], Some(0.08))?;
                let segs = whole_count(get_num_any(2, &["segs", "segments"], Some(12.0))?, &ctx)?;
                warn_if_clamped(self.scene, "tube", "segs", segs, 6, 64);
                let closed = kw.get("closed").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                viczx_sculpt_core::primitives::make_tube(&pts, r, segs, closed, op_id).map_err(|e| format!("{ctx}: {e}"))?
            }
            "extrude2d" => {
                let pts = kw
                    .get("points")
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing points"))?
                    .as_vec2_list(&ctx)?;
                let z0 = get_num(1, "z0", Some(0.0))?;
                let z1 = get_num(2, "z1", Some(1.0))?;
                if let Some(holes_v) = kw.get("holes") {
                    let mut holes: Vec<Vec<(f64, f64)>> = Vec::new();
                    if let Val::List(items) = holes_v {
                        for h in items {
                            holes.push(h.as_vec2_list(&ctx)?);
                        }
                    } else {
                        return Err(format!("{ctx}: holes must be list of 2D polygons"));
                    }
                    viczx_sculpt_core::curves::make_extrude_2d_with_holes(&pts, &holes, z0, z1, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?
                } else {
                    viczx_sculpt_core::primitives::make_extrude_2d(&pts, z0, z1, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?
                }
            }
            "pipe" | "hollow_cyl" => {
                let r_out = get_num_any(0, &["r_out", "ro", "outer", "r"], None)?;
                let r_in = get_num_any(1, &["r_in", "ri", "inner"], None)?;
                let h = get_num_any(2, &["h", "height", "len", "length"], None)?;
                let segs = whole_count(get_num_any(3, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "pipe", "segs", segs, 3, 128);
                let mut m = viczx_sculpt_core::primitives::make_pipe(r_out, r_in, h, segs, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                orient_along_axis(&mut m, kw.get("axis").or_else(|| pos.get(4)), &ctx)?;
                m
            }
            "loft" => {
                let secs_val = kw
                    .get("sections")
                    .or_else(|| kw.get("profiles"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing sections [(z, [(x,y),...]), ...]"))?;
                let mut sections: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
                if let Val::List(items) = secs_val {
                    for it in items {
                        if let Val::List(pair) = it {
                            if pair.len() == 2 {
                                let z = pair[0].as_num(&ctx)?;
                                let poly = pair[1].as_vec2_list(&ctx)?;
                                sections.push((z, poly));
                                continue;
                            }
                        }
                        return Err(format!("{ctx}: each loft section must be (z, [(x,y), ...])"));
                    }
                } else {
                    return Err(format!("{ctx}: sections must be a list"));
                }
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(24.0))?, &ctx)?;
                let thickness = get_num_any(2, &["thickness", "t", "wall"], Some(0.0))?;
                let align = kw
                    .get("align")
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(true);
                warn_if_clamped(self.scene, "loft", "segs", segs, 8, 128);
                viczx_sculpt_core::primitives::make_loft_ext(&sections, segs, thickness, align, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "sheet" => {
                let rows_val = kw
                    .get("rows")
                    .or_else(|| kw.get("grid"))
                    .or_else(|| kw.get("points"))
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing 3D point grid [[(x,y,z),...], ...]"))?;
                let mut grid: Vec<Vec<Vec3>> = Vec::new();
                if let Val::List(row_vals) = rows_val {
                    for rv in row_vals {
                        grid.push(rv.as_vec3_list(&ctx)?);
                    }
                } else {
                    return Err(format!("{ctx}: rows must be a list of 3D point lists"));
                }
                let thickness = get_num_any(1, &["thickness", "t", "wall"], Some(0.02))?;
                let wrap_u = kw
                    .get("wrap_u")
                    .or_else(|| kw.get("closed"))
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                viczx_sculpt_core::primitives::make_sheet(&grid, thickness, wrap_u, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "thread" | "helix" => {
                let r_min = get_num_any(0, &["r_minor", "r_min", "r_in", "r0", "r"], None)?;
                let r_maj = get_num_any(1, &["r_major", "r_maj", "r_out", "r1"], Some(r_min * 1.15))?;
                let pitch = get_num_any(2, &["pitch", "p"], Some(r_min * 0.3))?;
                let turns = get_num_any(3, &["turns", "n"], Some(4.0))?;
                let segs = whole_count(get_num_any(4, &["segs", "segments"], Some(28.0))?, &ctx)?;
                warn_if_clamped(self.scene, "thread", "segs", segs, 12, 96);
                if turns.is_finite() && turns * viczx_sculpt_core::primitives::THREAD_RINGS_PER_PITCH as f64 > viczx_sculpt_core::primitives::THREAD_MAX_RINGS as f64 {
                    let per = viczx_sculpt_core::primitives::THREAD_MAX_RINGS as f64 / turns;
                    self.scene.push_warning(format!(
                        "thread: turns={turns} exceeds full resolution ({} turns); only {per:.1} rings per pitch, the profile is under-sampled: stack shorter thread() segments",
                        viczx_sculpt_core::primitives::THREAD_MAX_RINGS / viczx_sculpt_core::primitives::THREAD_RINGS_PER_PITCH
                    ));
                }
                viczx_sculpt_core::primitives::make_thread(r_min, r_maj, pitch, turns, segs, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "sweep" => {
                let prof = kw
                    .get("profile")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing 2D profile"))?
                    .as_vec2_list(&ctx)?;
                let path = kw
                    .get("path")
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing 3D path"))?
                    .as_vec3_list(&ctx)?;
                let closed = kw.get("closed").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                let scale_end = kw.get("scale_end").or_else(|| kw.get("taper")).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(1.0);
                let twist_deg = kw.get("twist").or_else(|| kw.get("twist_deg")).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                if (scale_end - 1.0).abs() > 1e-6 || twist_deg.abs() > 1e-6 {
                    viczx_sculpt_core::curves::make_sweep_advanced(&prof, &path, scale_end, twist_deg, closed, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?
                } else {
                    viczx_sculpt_core::primitives::make_sweep(&prof, &path, closed, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?
                }
            }
            "text3d" | "text" => {
                let txt = kw
                    .get("text")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing text string"))?
                    .as_str(&ctx)?;
                let h = get_num_any(1, &["size", "h", "height"], Some(0.5))?;
                let d = get_num_any(2, &["depth", "d", "t"], Some(0.1))?;
                match kw.get("font") {
                    Some(font) => {
                        let bytes = self.scene.read_font_file(font.as_str(&ctx)?).map_err(|e| format!("{ctx}: {e}"))?;
                        viczx_sculpt_core::primitives::make_text_3d_font(txt, &bytes, h, d, op_id)
                            .map_err(|e| format!("{ctx}: {e}"))?
                    }
                    None => viczx_sculpt_core::primitives::make_text_3d(txt, h, d, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?,
                }
            }
            "gear" => {
                let teeth = whole_count(get_num_any(0, &["teeth", "z", "n"], None)?, &ctx)?;
                let module = get_num_any(1, &["module", "m"], Some(1.0))?;
                let h = get_num_any(2, &["h", "height"], Some(1.0))?;
                let pa = get_num_any(3, &["pressure_angle", "pa"], Some(20.0))?;
                let bore = get_num_any(4, &["bore", "bore_r"], Some(0.0))?;
                let helix = get_num_any(usize::MAX, &["helix"], Some(0.0))?;
                viczx_sculpt_core::primitives::make_gear_helical(teeth, module, h, pa, bore, helix, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "load_scene" | "load_solid" => {
                let path = kw.get("path").or_else(|| pos.first())
                    .ok_or_else(|| format!("{ctx}: missing GLB path or asset"))?.as_str(&ctx)?;
                let yup = kw.get("yup").or_else(|| pos.get(1))
                    .map(|value| value.as_bool(&ctx)).transpose()?;
                let parts = self.scene.load_glb_parts(path, yup)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                if name == "load_solid" {
                    viczx_sculpt_core::import::union_glb_parts(parts).map_err(|e| format!("{ctx}: {e}"))?
                } else {
                    let tx = self.scene.begin_transaction();
                    for (part, mesh) in parts {
                        if let Err(err) = self.scene.set_part(part.clone(), mesh) {
                            self.scene.abort_transaction(tx);
                            return Err(self.map_scene_err(&ctx, err));
                        }
                        self.vars.remove(&part);
                    }
                    return Ok(Val::Bool(true));
                }
            }
            "load" | "import" => {
                let path_or_key = kw
                    .get("path")
                    .or_else(|| kw.get("file"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing path/asset string"))?
                    .as_str(&ctx)?;
                let yup = kw
                    .get("yup")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?;
                self.scene
                    .load_asset_mesh_with_opts(path_or_key, yup)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            _ => {
                let mut known: Vec<&str> = CALL_NAMES.to_vec();
                known.extend_from_slice(PIPE_OP_NAMES);
                return Err(format!("{ctx}: unknown function '{name}'{}", unknown_name_hint(name, &known)));
            }
        };

        // Optional placement kwargs common to all primitives: rot=, at= (single OR multi-point!), z0=
        if let Some(rot) = kw.get("rot").or_else(|| kw.get("rotate")) {
            let rv = rot.as_vec3(&ctx)?;
            mesh.rotate_deg(rv.x, rv.y, rv.z);
        }
        if name != "arc_tube" {
            if let Some(at) = kw.get("at").or_else(|| kw.get("center")) {
                let pts = at.as_vec3_list(&ctx)?;
                if pts.len() > MAX_BATCH_POINTS {
                    return Err(format!("{ctx}: at=[...] count {} exceeds limit ({MAX_BATCH_POINTS})", pts.len()));
                }
                if pts.len() == 1 {
                    mesh.translate(pts[0]);
                } else if pts.len() > 1 {
                    let base = mesh;
                    let base_bb = base.aabb();
                    let mut combined = PolyMesh::new();
                    let mut inst_bbs: Vec<Aabb> = Vec::with_capacity(pts.len());
                    for p in pts {
                        let mut inst = base.clone();
                        inst.translate(p);
                        let ibb = if base_bb.is_valid() {
                            Aabb {
                                min: base_bb.min + p,
                                max: base_bb.max + p,
                            }
                        } else {
                            inst.aabb()
                        };
                        if combined.faces.is_empty() {
                            combined = inst;
                        } else if inst_bbs.iter().any(|b| b.overlaps(&ibb, 1e-5)) {
                            combined = viczx_sculpt_core::boolean::boolean_op(&combined, &inst, BoolOp::Union, None, op_id)
                                .map_err(|e| format!("{ctx}: {e}"))?;
                        } else {
                            combined.append_mesh(&inst);
                        }
                        if self.scene.max_faces_per_part > 0 && combined.faces.len() > self.scene.max_faces_per_part {
                            return Err(format!(
                                "{ctx}: at=[...] exceeded face limit ({} > {})",
                                combined.faces.len(),
                                self.scene.max_faces_per_part
                            ));
                        }
                        inst_bbs.push(ibb);
                    }
                    mesh = combined;
                }
            }
        }
        if name != "extrude2d" {
            if let Some(z0v) = kw.get("z0") {
                let z0 = z0v.as_num(&ctx)?;
                let bb = mesh.aabb();
                if bb.is_valid() {
                    mesh.translate(Vec3::new(0.0, 0.0, z0 - bb.min.z));
                }
            }
        }
        Ok(Val::Mesh(Arc::new(mesh)))
    }

    /// A mesh, or a list of meshes taken as their boolean union, so
    /// `[cyl(...) for i in range(n)] | flat()` and `add([a, b])` work.
    fn mesh_or_union(&mut self, v: Val, ctx: &str) -> Result<Arc<PolyMesh>, String> {
        match v {
            Val::List(items) => {
                let mut meshes = mesh_list(items, ctx)?;
                let first = meshes.remove(0);
                if meshes.is_empty() {
                    return Ok(Arc::new(first));
                }
                if first.open_surface || meshes.iter().any(|m| m.open_surface) {
                    return Err(format!("{ctx}: open surfaces cannot be merged into a solid; keep them as separate parts"));
                }
                let op_id = self.scene.next_op();
                viczx_sculpt_core::boolean::boolean_batch(&first, &meshes, BoolOp::Union, None, op_id)
                    .map(Arc::new)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            Val::Mesh(m) => Ok(m),
            other => other.as_mesh(ctx).map(Arc::new),
        }
    }

    fn apply_pipe_op(
        &mut self,
        mesh: Arc<PolyMesh>,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<PolyMesh, String> {
        let (mut out, certs) = self.apply_pipe_op_certified(mesh, None, op_name, pos, kw, line)?;
        if let Some((si, mf)) = certs {
            out.add_certificates(si, mf);
        }
        Ok(out)
    }

    fn apply_pipe_op_certified(
        &mut self,
        mesh: Arc<PolyMesh>,
        known_certs: Option<(bool, bool)>,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<(PolyMesh, Option<(bool, bool)>), String> {
        let res = if is_boolean_op(op_name) {
            self.apply_boolean_op_certified(mesh, known_certs, op_name, pos, kw, line)
                .map(|(m, certs)| (m, Some(certs)))
        } else {
            self.apply_pipe_op_inner(Arc::unwrap_or_clone(mesh), op_name, pos, kw, line)
                .map(|m| (m, None))
        };
        res.map_err(|err| attach_topic_usage_hint(op_name, err))
    }

    fn apply_boolean_op_certified(
        &mut self,
        mesh: Arc<PolyMesh>,
        known_certs: Option<(bool, bool)>,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<(PolyMesh, (bool, bool)), String> {
        let ctx = format!("line {line}: | {op_name}()");
        if let Some(allowed) = allowed_pipe_kwargs(op_name) {
            check_allowed_kwargs(&kw, allowed, &ctx)?;
        }
        check_positional_count(pos.len(), max_pipe_positional(op_name), allowed_pipe_kwargs(op_name), &ctx)?;
        if pos.is_empty() && kw.is_empty() && op_name == "union" {
            // `[a, b, c] | union()`: the piped list was already merged into `mesh`
            let certs = known_certs
                .unwrap_or_else(|| (mesh.self_intersection_certified(), mesh.manifold_certified()));
            return Ok((Arc::unwrap_or_clone(mesh), certs));
        }
        let op_id = self.scene.next_op();
        let kind = match op_name {
            "add" | "union" => BoolOp::Union,
            "intersect" => BoolOp::Intersect,
            _ => BoolOp::Difference,
        };
        let operand = pos.first().or_else(|| kw.get("other")).ok_or(format!("{ctx}: missing operand"))?;
        // A list operand stands for its union: add/cut take every mesh as a tool;
        // intersect keeps what lies inside any of them.
        let mut others: Vec<PolyMesh> = match operand {
            Val::List(items) => mesh_list(items.clone(), &ctx)?,
            v => vec![v.as_mesh(&ctx)?],
        };
        if mesh.open_surface || others.iter().any(|m| m.open_surface) {
            return Err(format!("{ctx}: open surfaces cannot be used in add/cut/intersect"));
        }
        let vol_before = (kind == BoolOp::Union).then(|| mesh.signed_volume());
        if kind == BoolOp::Intersect && others.len() > 1 {
            let first = others.remove(0);
            let (u, _) = viczx_sculpt_core::boolean::boolean_batch_owned_certified(
                first,
                None,
                &others,
                BoolOp::Union,
                None,
                op_id,
            )
            .map_err(|e| format!("{ctx}: {e}"))?;
            others = vec![u];
        }
        let placements = if let Some(at) = kw.get("at") {
            let pts = at.as_vec3_list(&ctx)?;
            if pts.len() > MAX_BATCH_POINTS {
                return Err(format!("{ctx}: at=[...] count {} exceeds limit ({MAX_BATCH_POINTS})", pts.len()));
            }
            pts
        } else {
            vec![Vec3::ZERO]
        };
        if placements.len() * others.len() > MAX_BATCH_POINTS {
            return Err(format!(
                "{ctx}: {} tools x {} placements exceeds limit ({MAX_BATCH_POINTS})",
                others.len(),
                placements.len()
            ));
        }
        let result: Result<(PolyMesh, (bool, bool)), String> = if placements.len() * others.len() > 1 {
            let tools: Vec<PolyMesh> = placements
                .iter()
                .flat_map(|&p| {
                    others.iter().map(move |o| {
                        let mut inst = o.clone();
                        if p.len_sq() > 1e-12 {
                            inst.translate(p);
                        }
                        inst
                    })
                })
                .collect();
            match Arc::try_unwrap(mesh) {
                Ok(owned) => viczx_sculpt_core::boolean::boolean_batch_owned_certified(
                    owned,
                    known_certs,
                    &tools,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
                Err(shared) => viczx_sculpt_core::boolean::boolean_batch_certified(
                    &shared,
                    known_certs,
                    &tools,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
            }
        } else if let (Some(&p), Some(o)) = (placements.first(), others.pop()) {
            let mut inst = o;
            if p.len_sq() > 1e-12 {
                inst.translate(p);
            }
            match Arc::try_unwrap(mesh) {
                Ok(owned) => viczx_sculpt_core::boolean::boolean_op_owned_certified(
                    owned,
                    known_certs,
                    &inst,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
                Err(shared) => viczx_sculpt_core::boolean::boolean_op_certified(
                    &shared,
                    known_certs,
                    &inst,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
            }
        } else {
            let out = Arc::unwrap_or_clone(mesh);
            let certs = known_certs.unwrap_or((false, false));
            Ok((out, certs))
        };
        if let (Ok((out, _)), Some(before)) = (&result, vol_before) {
            if before.abs() > 1e-18 && (out.signed_volume() - before).abs() <= 1e-9 * before.abs() {
                self.scene.push_warning(format!(
                    "{ctx}: the added shape lies entirely inside the part, so nothing visible was added (move it out, or use stick(base, dir=) to seat it on the surface)"
                ));
            }
        }
        result
    }

    fn apply_pipe_op_inner(
        &mut self,
        mut mesh: PolyMesh,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<PolyMesh, String> {
        let ctx = format!("line {line}: | {op_name}()");
        if let Some(allowed) = allowed_pipe_kwargs(op_name) {
            check_allowed_kwargs(&kw, allowed, &ctx)?;
        }
        check_positional_count(pos.len(), max_pipe_positional(op_name), allowed_pipe_kwargs(op_name), &ctx)?;
        let op_id = self.scene.next_op();
        match op_name {
            "bevel" => {
                let sel_s = kw.get("edges").or_else(|| pos.first()).ok_or(format!("{ctx}: missing edges selector"))?.as_str(&ctx)?;
                let sel = EdgeSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?;
                let w = kw
                    .get("w")
                    .or_else(|| kw.get("width"))
                    .or_else(|| kw.get("r"))
                    .or_else(|| kw.get("radius"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing width"))?
                    .as_num(&ctx)?;
                let segs = whole_count(
                    kw.get("segs")
                        .or_else(|| kw.get("segments"))
                        .or_else(|| pos.get(2))
                        .map(|v| v.as_num(&ctx))
                        .transpose()?
                        .unwrap_or(1.0),
                    &ctx,
                )?;
                let (out, warn) = viczx_sculpt_core::ops::bevel_edges_with_warning(&mesh, &sel, w, segs, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                if let Some(msg) = warn {
                    self.scene.push_warning(msg);
                }
                Ok(out)
            }
            "shell" => {
                let t = kw
                    .get("t")
                    .or_else(|| kw.get("thickness"))
                    .or_else(|| kw.get("wall"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing thickness"))?
                    .as_num(&ctx)?;
                let open_top = kw.get("open_top").or_else(|| pos.get(1)).map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(true);
                viczx_sculpt_core::ops::shell_solid(&mesh, t, open_top, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "extrude" => {
                let sel_s = kw.get("faces").or_else(|| pos.first()).ok_or(format!("{ctx}: missing faces selector"))?.as_str(&ctx)?;
                let sel = FaceSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?;
                let dist = kw.get("dist").or_else(|| kw.get("d")).or_else(|| pos.get(1)).ok_or(format!("{ctx}: missing dist"))?.as_num(&ctx)?;
                viczx_sculpt_core::ops::extrude_faces(&mesh, &sel, dist, None, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "inset" => {
                let sel_s = kw.get("faces").or_else(|| pos.first()).ok_or(format!("{ctx}: missing faces selector"))?.as_str(&ctx)?;
                let sel = FaceSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?;
                let amt = kw.get("amt").or_else(|| kw.get("amount")).or_else(|| pos.get(1)).ok_or(format!("{ctx}: missing amount"))?.as_num(&ctx)?;
                let depth = kw.get("depth").or_else(|| pos.get(2)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                viczx_sculpt_core::ops::inset_faces(&mesh, &sel, amt, depth, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "subsurf" | "subdiv" => {
                let lv = kw
                    .get("levels")
                    .or_else(|| kw.get("level"))
                    .or_else(|| kw.get("n"))
                    .or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(1.0);
                let lv = whole_count(lv, &ctx)?;
                warn_if_clamped(self.scene, "subsurf", "levels", lv, 0, 4);
                let crease_deg = if let Some(cv) = kw.get("crease").or_else(|| pos.get(1)) {
                    match cv {
                        Val::Bool(true) => Some(55.0),
                        Val::Bool(false) => None,
                        Val::Num(deg) if deg.is_finite() && *deg > 0.0 => Some(*deg),
                        Val::Num(deg) if deg.is_finite() && *deg <= 0.0 => None,
                        _ => {
                            return Err(format!(
                                "{ctx}: invalid crease value (expected bool or finite angle in degrees)"
                            ))
                        }
                    }
                } else {
                    None
                };
                let eff_lv = lv.min(4);
                if self.scene.max_faces_per_part > 0 && eff_lv > 0 {
                    let corners: usize = mesh.faces.iter().map(|f| f.verts.len()).sum();
                    let est_faces = corners.saturating_mul(4usize.saturating_pow((eff_lv - 1) as u32));
                    if est_faces > self.scene.max_faces_per_part {
                        return Err(format!(
                            "{ctx}: subsurf({lv}) would produce ~{est_faces} faces, exceeding max_faces_per_part ({})",
                            self.scene.max_faces_per_part
                        ));
                    }
                }
                Ok(viczx_sculpt_core::ops::subsurf_catmull_clark_creased(&mesh, lv, crease_deg, op_id))
            }
            "move" | "translate" => {
                let v = if pos.len() == 1 {
                    pos[0].as_vec3(&ctx)?
                } else {
                    Vec3::new(
                        pos.first().map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0),
                        pos.get(1).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0),
                        pos.get(2).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0),
                    )
                };
                mesh.translate(v);
                Ok(mesh)
            }
            "rot" | "rotate" => {
                let rx = pos.first().map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                let ry = pos.get(1).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                let rz = pos.get(2).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                mesh.rotate_deg(rx, ry, rz);
                Ok(mesh)
            }
            "scale" => {
                let sx = pos.first().ok_or(format!("{ctx}: missing scale"))?.as_num(&ctx)?;
                let sy = pos.get(1).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(sx);
                let sz = pos.get(2).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(sy);
                if !sx.is_finite() || !sy.is_finite() || !sz.is_finite()
                    || sx.abs() <= 1e-9 || sy.abs() <= 1e-9 || sz.abs() <= 1e-9
                {
                    return Err(format!("{ctx}: scale requires non-zero finite axes (sx={sx}, sy={sy}, sz={sz})"));
                }
                mesh.scale(Vec3::new(sx, sy, sz));
                Ok(mesh)
            }
            "align_z0" => {
                let z = pos.first().map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                let bb = mesh.aabb();
                if bb.is_valid() {
                    mesh.translate(Vec3::new(0.0, 0.0, z - bb.min.z));
                }
                Ok(mesh)
            }
            "align" => {
                let ax = kw.get("axis").or_else(|| pos.first()).ok_or(format!("{ctx}: missing axis"))?.as_str(&ctx)?
                    .chars().next().ok_or_else(|| format!("{ctx}: invalid axis '' (use x, y, z)"))?;
                let mode = kw.get("mode").or_else(|| pos.get(1)).map(|v| v.as_str(&ctx)).transpose()?.unwrap_or("min");
                let val = kw.get("val").or_else(|| kw.get("to")).or_else(|| pos.get(2)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                viczx_sculpt_core::spatial::align_mesh(&mut mesh, ax, mode, val).map_err(|e| format!("{ctx}: {e}"))?;
                Ok(mesh)
            }
            "stick" => {
                let base = pos.first().or_else(|| kw.get("base")).ok_or(format!("{ctx}: missing base part"))?.as_mesh(&ctx)?;
                let dir = kw.get("dir").or_else(|| pos.get(1)).map(|v| v.as_vec3(&ctx)).transpose()?.unwrap_or(Vec3::new(0.0, -1.0, 0.0));
                let sink = kw.get("sink").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.4);
                viczx_sculpt_core::spatial::stick_to_mesh(&mut mesh, &base, dir, sink).map_err(|e| format!("{ctx}: {e}"))?;
                Ok(mesh)
            }
            "on" | "place_on" => {
                let base = pos.first().or_else(|| kw.get("base")).ok_or(format!("{ctx}: missing base part"))?.as_mesh(&ctx)?;
                let gap = kw.get("gap").or_else(|| pos.get(1)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                viczx_sculpt_core::spatial::place_on_mesh(&mut mesh, &base, gap);
                Ok(mesh)
            }
            "mat" | "material" => {
                // `material("frosted_plastic", ...)` (and `mat(preset=...)`) start from a physical preset;
                // any other `mat("name", ...)` keeps the free-name behaviour unless the name is a preset.
                let preset_mat = resolve_material_preset(op_name, &pos, &kw, &ctx)?;
                let defaults = preset_mat.unwrap_or_else(|| viczx_sculpt_core::Material {
                    color: [0.78, 0.80, 0.84, 1.0],
                    roughness: 0.5,
                    ..Default::default()
                });
                let default_name = defaults.name.clone();
                let mname = kw.get("name").or_else(|| pos.first()).map(|v| v.as_str(&ctx)).transpose()?.unwrap_or(if default_name == "default" { "mat" } else { default_name.as_str() }).to_string();
                let mut rgba = if let Some(cv) = kw.get("color").or_else(|| pos.get(1)) {
                    cv.as_rgba(&ctx)?
                } else {
                    defaults.color
                };
                let metallic = kw.get("metallic").or_else(|| kw.get("m")).or_else(|| pos.get(2)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(defaults.metallic as f64) as f32;
                let roughness = kw.get("roughness").or_else(|| kw.get("r")).or_else(|| pos.get(3)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(defaults.roughness as f64) as f32;
                if let Some(av) = kw.get("alpha").or_else(|| kw.get("opacity")).or_else(|| kw.get("a")).or_else(|| pos.get(4)) {
                    rgba[3] = av.as_num(&ctx)? as f32;
                }
                rgba = [
                    rgba[0].clamp(0.0, 1.0),
                    rgba[1].clamp(0.0, 1.0),
                    rgba[2].clamp(0.0, 1.0),
                    rgba[3].clamp(0.0, 1.0),
                ];
                let emissive = if let Some(ev) = kw.get("emissive") {
                    let v = ev.as_vec3(&ctx)?;
                    [
                        (v.x as f32).clamp(0.0, 1.0),
                        (v.y as f32).clamp(0.0, 1.0),
                        (v.z as f32).clamp(0.0, 1.0),
                    ]
                } else {
                    defaults.emissive
                };
                let emissive_strength = kw
                    .get("emissive_strength")
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(defaults.emissive_strength as f64) as f32;
                let transmission = kw
                    .get("transmission")
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(defaults.transmission as f64) as f32;
                let ior = kw
                    .get("ior")
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(defaults.ior as f64) as f32;
                let double_sided = kw
                    .get("double_sided")
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(defaults.double_sided);
                let tag_filter = kw.get("faces").or_else(|| kw.get("tag")).map(|v| v.as_str(&ctx)).transpose()?;
                // `image="file.png"` goes through the same filesystem checks as load().
                let (image, image_mime) = match kw.get("image").map(|v| v.as_str(&ctx)).transpose()? {
                    Some(path) => {
                        let bytes = self.scene.load_asset_bytes(path).map_err(|e| format!("{ctx}: {e}"))?;
                        let mime = viczx_sculpt_core::mesh::sniff_image_mime(&bytes)
                            .ok_or_else(|| format!("{ctx}: image '{path}' must be PNG or JPEG"))?;
                        (Some(Arc::new(bytes)), Some(mime.to_string()))
                    }
                    None => (None, None),
                };
                let mut mat = viczx_sculpt_core::Material {
                    image,
                    image_mime,
                    name: mname,
                    color: rgba,
                    metallic: metallic.clamp(0.0, 1.0),
                    roughness: roughness.clamp(0.0, 1.0),
                    emissive,
                    emissive_strength: emissive_strength.max(0.0),
                    transmission: transmission.clamp(0.0, 1.0),
                    ior: ior.clamp(1.0, 3.0),
                    double_sided,
                    texture: None,
                    ..defaults
                };
                apply_material_extras(&mut mat, &kw, &ctx)?;
                let needs_uv = mat.image.is_some() && mesh.faces.iter().all(|f| f.uvs.is_empty());
                mesh.assign_material(mat, tag_filter);
                if needs_uv {
                    viczx_sculpt_core::uv::unwrap_lscm(&mut mesh, 45.0, 0.01).map_err(|e| format!("{ctx}: {e}"))?;
                }
                Ok(mesh)
            }
            "color" => {
                let mut rgba = if pos.len() == 1 {
                    pos[0].as_rgba(&ctx)?
                } else {
                    let r = pos.first().ok_or(format!("{ctx}: missing r"))?.as_num(&ctx)? as f32;
                    let g = pos.get(1).ok_or(format!("{ctx}: missing g"))?.as_num(&ctx)? as f32;
                    let b = pos.get(2).ok_or(format!("{ctx}: missing b"))?.as_num(&ctx)? as f32;
                    let a = pos.get(3).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(1.0) as f32;
                    [r, g, b, a]
                };
                if let Some(av) = kw.get("alpha").or_else(|| kw.get("opacity")).or_else(|| kw.get("a")) {
                    rgba[3] = av.as_num(&ctx)? as f32;
                }
                rgba = [
                    rgba[0].clamp(0.0, 1.0),
                    rgba[1].clamp(0.0, 1.0),
                    rgba[2].clamp(0.0, 1.0),
                    rgba[3].clamp(0.0, 1.0),
                ];
                let tag_filter = kw.get("faces").or_else(|| kw.get("tag")).map(|v| v.as_str(&ctx)).transpose()?;
                let name = if rgba[3] < 1.0 - 1e-4 {
                    format!("rgba_{:.2}_{:.2}_{:.2}_{:.2}", rgba[0], rgba[1], rgba[2], rgba[3])
                } else {
                    format!("rgb_{:.2}_{:.2}_{:.2}", rgba[0], rgba[1], rgba[2])
                };
                let mat = viczx_sculpt_core::Material {
                    name,
                    color: rgba,
                    metallic: 0.0,
                    roughness: 0.5,
                    ..Default::default()
                };
                mesh.assign_material(mat, tag_filter);
                Ok(mesh)
            }
            "mirror" => {
                let ax = pos.first().or_else(|| kw.get("axis")).ok_or(format!("{ctx}: missing axis"))?.as_str(&ctx)?
                    .chars().next().ok_or_else(|| format!("{ctx}: invalid axis '' (use x, y, z)"))?;
                let u = kw.get("union").or_else(|| pos.get(1)).map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(true);
                viczx_sculpt_core::ops::mirror_mesh(&mesh, ax, u, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "pattern_linear" | "array" => {
                let cnt = whole_count(kw.get("count").or_else(|| kw.get("n")).or_else(|| pos.first()).ok_or(format!("{ctx}: missing count"))?.as_num(&ctx)?, &ctx)?;
                let step = kw.get("step").or_else(|| pos.get(1)).ok_or(format!("{ctx}: missing step (dx,dy,dz)"))?.as_vec3(&ctx)?;
                let u = kw.get("union").or_else(|| pos.get(2)).map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(true);
                viczx_sculpt_core::ops::array_linear_bounded(&mesh, cnt, step, u, self.scene.max_faces_per_part, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "pattern_radial" | "radial" => {
                let cnt = whole_count(kw.get("count").or_else(|| kw.get("n")).or_else(|| pos.first()).ok_or(format!("{ctx}: missing count"))?.as_num(&ctx)?, &ctx)?;
                let (pos_r, pos_u) = match pos.get(1) {
                    Some(Val::Bool(_)) => (None, pos.get(1)),
                    Some(_) => (pos.get(1), pos.get(2)),
                    None => (None, None),
                };
                let radius = kw.get("r").or_else(|| kw.get("radius")).or(pos_r).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                let axis = axis_letter(kw.get("axis"), &ctx)?;
                let u = kw.get("union").or(pos_u).map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(true);
                viczx_sculpt_core::ops::array_radial_ex_bounded(&mesh, cnt, radius, axis, u, self.scene.max_faces_per_part, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "decimate" | "lod" => {
                let ratio = kw.get("ratio").or_else(|| pos.first()).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.5);
                let target_faces = kw.get("faces").or_else(|| kw.get("target_faces")).map(|v| v.as_num(&ctx)).transpose()?.map(|x| x.max(4.0) as usize);
                viczx_sculpt_core::ops::decimate_mesh(&mesh, ratio, target_faces, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "displace" if kw.contains_key("expr") => {
                let src = kw["expr"].as_str(&ctx)?;
                let subdiv = kw.get("subdiv").map(|v| v.as_num(&ctx)).transpose()?;
                let max_edge = kw.get("max_edge").map(|v| v.as_num(&ctx)).transpose()?;
                let subdiv = match (subdiv, max_edge) {
                    (Some(sd), _) => whole_count(sd, &ctx)?,
                    (None, None) => 2,
                    (None, Some(_)) => 0,
                };
                let seed = kw.get("seed").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                viczx_sculpt_core::shaping::displace_expr(&mesh, src, subdiv, max_edge, seed.abs() as u64)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "displace" => {
                let amp = kw.get("amp").or_else(|| pos.first()).ok_or(format!("{ctx}: missing amp"))?.as_num(&ctx)?;
                let scale = kw.get("scale").or_else(|| pos.get(1)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(1.0);
                let seed = kw.get("seed").or_else(|| pos.get(2)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                let octaves = kw.get("octaves").or_else(|| pos.get(3)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(3.0);
                viczx_sculpt_core::ps2::displace(&mesh, amp, scale, seed.abs() as u64, octaves.clamp(1.0, 8.0) as usize)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "hull" => viczx_sculpt_core::hull::convex_hull(&mesh.verts, op_id).map_err(|e| format!("{ctx}: {e}")),
            "rig" => {
                let list = pos.first().ok_or(format!("{ctx}: rig() needs a bone list"))?;
                let specs = parse_bone_specs(list, &ctx)?;
                viczx_sculpt_core::rig::rig_mesh(&mut mesh, &specs).map_err(|e| format!("{ctx}: {e}"))?;
                Ok(mesh)
            }
            "pose" => {
                let list = pos.first().ok_or(format!("{ctx}: pose() needs a list of (bone, rx, ry, rz)"))?;
                let Val::List(items) = list else {
                    return Err(format!("{ctx}: expected a list of (bone, rx, ry, rz) tuples"));
                };
                let mut poses = Vec::with_capacity(items.len());
                for it in items {
                    match it {
                        Val::List(t) if t.len() == 4 => {
                            let bone = viczx_sculpt_core::rig::bone_index(&mesh, t[0].as_str(&ctx)?)
                                .map_err(|e| format!("{ctx}: {e}"))?;
                            poses.push((bone, [t[1].as_num(&ctx)?, t[2].as_num(&ctx)?, t[3].as_num(&ctx)?]));
                        }
                        _ => return Err(format!("{ctx}: each pose is (\"bone\", rx, ry, rz)")),
                    }
                }
                viczx_sculpt_core::rig::apply_pose(&mut mesh, &poses).map_err(|e| format!("{ctx}: {e}"))?;
                Ok(mesh)
            }
            "anim" => {
                let name = pos.first().ok_or(format!("{ctx}: anim() needs a name"))?.as_str(&ctx)?.to_string();
                let fps = kw.get("fps").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(24.0);
                let raw = kw.get("keys").ok_or(format!("{ctx}: anim() needs keys=[(time, \"bone\", rx, ry, rz), ...]"))?;
                let Val::List(items) = raw else {
                    return Err(format!("{ctx}: keys must be a list of (time, \"bone\", rx, ry, rz) tuples"));
                };
                let mut keys = Vec::with_capacity(items.len());
                for it in items {
                    match it {
                        Val::List(t) if t.len() == 5 => {
                            let bone = viczx_sculpt_core::rig::bone_index(&mesh, t[1].as_str(&ctx)?)
                                .map_err(|e| format!("{ctx}: {e}"))?;
                            keys.push(viczx_sculpt_core::rig::RotKey {
                                time: t[0].as_num(&ctx)?,
                                bone,
                                rot_deg: [t[2].as_num(&ctx)?, t[3].as_num(&ctx)?, t[4].as_num(&ctx)?],
                            });
                        }
                        _ => return Err(format!("{ctx}: each key is (time, \"bone\", rx, ry, rz)")),
                    }
                }
                viczx_sculpt_core::rig::add_animation(&mut mesh, &name, fps, keys).map_err(|e| format!("{ctx}: {e}"))?;
                Ok(mesh)
            }
            "wrap" => {
                let r = kw.get("radius").or_else(|| kw.get("r")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: wrap needs a radius"))?.as_num(&ctx)?;
                let axis = kw.get("axis").map(|v| v.as_str(&ctx)).transpose()?.unwrap_or("z");
                viczx_sculpt_core::shaping::wrap(&mesh, r, axis_char(axis, &ctx)?).map_err(|e| format!("{ctx}: {e}"))
            }
            "ribs" => {
                let n = kw.get("n").or_else(|| pos.first()).ok_or(format!("{ctx}: ribs needs a count, e.g. ribs(24, 0.002)"))?.as_num(&ctx)?;
                let depth = kw.get("depth").or_else(|| pos.get(1)).ok_or(format!("{ctx}: ribs needs a depth"))?.as_num(&ctx)?;
                let opt = |k: &str| -> Result<Option<f64>, String> { kw.get(k).map(|v| v.as_num(&ctx)).transpose() };
                let axis = kw.get("axis").map(|v| v.as_str(&ctx)).transpose()?.unwrap_or("z");
                let opts = viczx_sculpt_core::shaping::RibOpts {
                    n: whole_count(n, &ctx)?,
                    depth,
                    z0: opt("z0")?,
                    z1: opt("z1")?,
                    axis: axis_char(axis, &ctx)?,
                    width: opt("width")?.unwrap_or(0.5),
                };
                viczx_sculpt_core::shaping::ribs(&mesh, &opts).map_err(|e| format!("{ctx}: {e}"))
            }
            "fur" => {
                let length = kw.get("length").or_else(|| pos.first()).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.016);
                let count = match kw.get("count") {
                    Some(v) => whole_count(v.as_num(&ctx)?, &ctx)?,
                    None => 2500,
                };
                let seed = kw.get("seed").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0).abs() as u64;
                let mut exclude = Vec::new();
                if let Some(v) = kw.get("exclude") {
                    let Val::List(items) = v else {
                        return Err(format!("{ctx}: exclude must be a list of ((x, y, z), r) pairs"));
                    };
                    for item in items {
                        match item {
                            Val::List(pair) if pair.len() == 2 => {
                                exclude.push((pair[0].as_vec3(&ctx)?, pair[1].as_num(&ctx)?));
                            }
                            _ => return Err(format!("{ctx}: each exclude entry is ((x, y, z), r)")),
                        }
                    }
                }
                viczx_sculpt_core::creature::fur(&mesh, length, count, seed, &exclude, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "budget" => {
                let tris = kw.get("tris").or_else(|| kw.get("triangles")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing triangle budget"))?.as_num(&ctx)?;
                viczx_sculpt_core::ps2::budget(&mesh, tris.clamp(4.0, 5.0e6) as usize, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "blend" => {
                let mut shapes = vec![Arc::new(mesh)];
                for v in &pos {
                    collect_meshes(v, &mut shapes, &ctx)?;
                }
                blend_shapes(shapes, &kw, op_id, &ctx)
            }
            "paint" => {
                paint_mesh(&mut mesh, &pos, &kw, &ctx)?;
                Ok(mesh)
            }
            "layer" => {
                layer_mesh(&mut mesh, &pos, &kw, &ctx, self.scene)?;
                Ok(mesh)
            }
            "uv_box" => {
                let scale = kw.get("scale").or_else(|| pos.first()).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(1.0);
                viczx_sculpt_core::ps2::uv_box(&mesh, scale).map_err(|e| format!("{ctx}: {e}"))
            }
            "smooth" => {
                let angle = kw.get("angle").or_else(|| pos.first()).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(35.0);
                let weighted = kw.get("weighted").or_else(|| pos.get(1)).map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(true);
                mesh.smooth_angle_deg = Some(angle.clamp(0.0, 180.0));
                mesh.weighted_normals = weighted;
                Ok(mesh)
            }
            "flat" => {
                mesh.smooth_angle_deg = None;
                mesh.weighted_normals = false;
                Ok(mesh)
            }
            "pivot" => {
                let v = kw
                    .get("at")
                    .or_else(|| kw.get("mode"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing pivot (\"origin\", \"center\", \"base\" or (x, y, z))"))?;
                mesh.pivot = Some(match v {
                    Val::List(_) => {
                        let p = v.as_vec3(&ctx)?;
                        viczx_sculpt_core::Pivot::Point([p.x, p.y, p.z])
                    }
                    _ => viczx_sculpt_core::Pivot::parse(v.as_str(&ctx)?).map_err(|e| format!("{ctx}: {e}"))?,
                });
                Ok(mesh)
            }
            "solidify" => {
                let t = kw.get("t").or_else(|| kw.get("thickness")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing thickness"))?.as_num(&ctx)?;
                let offset = kw.get("offset").or_else(|| pos.get(1)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(-1.0);
                let open_top = kw.get("open_top").or_else(|| pos.get(2)).map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                viczx_sculpt_core::deform::solidify_mesh(&mesh, t, offset, open_top, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "deform" => {
                let mode = kw.get("mode").or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing deform mode (bend|twist|taper|curve|lattice)"))?.as_str(&ctx)?;
                // The parameter each positional argument fills, as the arms below read them: the 3rd is
                // the angle for bend and twist and the factor for taper. Any other mode is left unchecked
                // so that deform_simple reports it as unknown.
                let slots: Option<&[&str]> = match mode.to_lowercase().as_str() {
                    "curve" => Some(&["mode", "path", "axis"]),
                    "lattice" => Some(&["mode", "corners"]),
                    "bend" | "twist" => Some(&["mode", "axis", "angle"]),
                    "taper" => Some(&["mode", "axis", "factor"]),
                    _ => None,
                };
                if let Some(slots) = slots {
                    check_positional_slots(pos.len(), slots, &kw, &ctx)?;
                }
                match mode.to_lowercase().as_str() {
                    "curve" => {
                        let path = kw.get("path").or_else(|| pos.get(1))
                            .ok_or(format!("{ctx}: deform('curve') missing path=[(x,y,z),...]"))?.as_vec3_list(&ctx)?;
                        let axis = axis_letter(kw.get("axis").or_else(|| pos.get(2)), &ctx)?;
                        viczx_sculpt_core::deform::deform_curve(&mesh, &path, axis, op_id).map_err(|e| format!("{ctx}: {e}"))
                    }
                    "lattice" => {
                        let pts = kw.get("corners").or_else(|| pos.get(1))
                            .ok_or(format!("{ctx}: deform('lattice') missing 8 corner points"))?.as_vec3_list(&ctx)?;
                        let corners: [Vec3; 8] = pts.try_into().map_err(|pts: Vec<Vec3>| {
                            format!("{ctx}: deform('lattice') requires exactly 8 corner points, got {}", pts.len())
                        })?;
                        viczx_sculpt_core::deform::deform_lattice(&mesh, &corners, op_id).map_err(|e| format!("{ctx}: {e}"))
                    }
                    _ => {
                        let axis = axis_letter(kw.get("axis").or_else(|| pos.get(1)), &ctx)?;
                        let angle = kw.get("angle").or_else(|| pos.get(2)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(45.0);
                        let factor = kw.get("factor").or_else(|| pos.get(2)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.5);
                        let subdivs = whole_count(kw.get("subdivs").map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0), &ctx)?;
                        viczx_sculpt_core::deform::deform_simple(&mesh, mode, axis, angle, factor, subdivs, op_id)
                            .map_err(|e| format!("{ctx}: {e}"))
                    }
                }
            }
            "unwrap" | "uv" => {
                let angle = kw.get("angle").or_else(|| pos.first()).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(45.0);
                let margin = kw.get("margin").or_else(|| pos.get(1)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.01) as f32;
                let stats = viczx_sculpt_core::uv::unwrap_lscm(&mut mesh, angle, margin).map_err(|e| format!("{ctx}: {e}"))?;
                self.scene.push_note(format!(
                    "uv: charts={} util={:.1}% stretch={:.3} inv={}",
                    stats.charts, stats.utilization * 100.0, stats.mean_stretch, stats.inverted_tris
                ));
                Ok(mesh)
            }
            "vcolor" | "bake_color" => {
                let mut params = viczx_sculpt_core::ops::VColorParams::default();
                if let Some(cv) = kw.get("color").or_else(|| pos.first()) {
                    params.color = Some(cv.as_rgba(&ctx)?);
                }
                if let Some(lv) = kw.get("low") {
                    params.low = Some(lv.as_rgba(&ctx)?);
                }
                if let Some(hv) = kw.get("high") {
                    params.high = Some(hv.as_rgba(&ctx)?);
                }
                if params.low.is_some() != params.high.is_some() {
                    return Err(format!("{ctx}: gradient requires both low= and high= colors"));
                }
                if let Some(axv) = kw.get("axis") {
                    let s = axv.as_str(&ctx)?;
                    params.axis = match s.to_ascii_lowercase().as_str() {
                        "x" => 0,
                        "y" => 1,
                        "z" => 2,
                        _ => return Err(format!("{ctx}: axis must be x, y, or z (got '{s}')")),
                    };
                }
                if let Some(sv) = kw.get("sun") {
                    params.sun = Some(sv.as_vec3(&ctx)?);
                }
                if let Some(shv) = kw.get("shadow") {
                    params.shadow = Some(shv.as_rgba(&ctx)?);
                }
                if let Some(av) = kw.get("ambient") {
                    params.ambient = av.as_num(&ctx)? as f32;
                }
                if let Some(stv) = kw.get("steps") {
                    params.steps = whole_count(stv.as_num(&ctx)?, &ctx)? as u32;
                }
                if let Some(aov) = kw.get("ao") {
                    params.ao = aov.as_num(&ctx)? as f32;
                }
                if let Some(fv) = kw.get("faces") {
                    let sel_s = fv.as_str(&ctx)?;
                    params.selector = Some(FaceSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?);
                }
                if let Some(mv) = kw.get("multiply") {
                    params.multiply = mv.as_bool(&ctx)?;
                }
                viczx_sculpt_core::ops::op_vcolor(&mesh, &params).map_err(|e| format!("{ctx}: {e}"))
            }
            "remesh" => {
                let vs = kw.get("voxel_size").or_else(|| kw.get("size")).or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                viczx_sculpt_core::remesh::remesh_voxel(&mesh, vs, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "bisect" => {
                let n = kw.get("normal").or_else(|| pos.first())
                    .map(|v| v.as_vec3(&ctx)).transpose()?.unwrap_or(Vec3::Z);
                let offset = kw.get("offset").or_else(|| pos.get(1)).map(|v| v.as_num(&ctx)).transpose()?.unwrap_or(0.0);
                let clear_inner = kw.get("clear_inner").or_else(|| pos.get(2)).map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                viczx_sculpt_core::remesh::bisect_mesh(&mesh, n, offset, clear_inner, op_id).map_err(|e| format!("{ctx}: {e}"))
            }
            "group" => {
                let path = kw.get("path").or_else(|| kw.get("name")).or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing group path (e.g. | group(\"pavilion/drum\"))"))?.as_str(&ctx)?;
                self.pending_group = Some(path.to_string());
                Ok(mesh)
            }
            _ => Err(format!("{ctx}: unknown pipeline op '{op_name}'{}", unknown_name_hint(op_name, PIPE_OP_NAMES))),
        }
    }
}

pub fn eval_pipe(scene: &mut Scene, src: &str) -> Result<(), String> {
    eval_pipe_typed(scene, src).map_err(|e| e.to_string())
}

pub fn eval_pipe_typed(scene: &mut Scene, src: &str) -> Result<(), crate::LangError> {
    let toks = tokenize(src).map_err(crate::LangError::Message)?;
    let mut vars = HashMap::new();
    for (k, &v) in scene.scalars() {
        vars.insert(k.clone(), Val::Num(v));
    }
    let mut p = Parser {
        toks,
        pos: 0,
        depth: 0,
        stmts: 0,
        comp_steps: 0,
        macro_depth: 0,
        macro_calls: 0,
        scene,
        vars,
        macros: HashMap::new(),
        last_stmt_bare_selector: None,
        pending_group: None,
        bool_read_depth: 0,
        consumed_reads: Vec::new(),
        refined_reads: Vec::new(),
        invariant_err: None,
    };
    p.run().map_err(|msg| p.invariant_err.take().unwrap_or(crate::LangError::Message(msg)))
}
