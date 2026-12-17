//! Procedural textures added by viczx-sculpt. A texture is a function of 3D position, so it has no
//! seams and no stretching: the preview renderer evaluates it per pixel and GLB export bakes it
//! into base colour, roughness/metallic and normal maps.

use crate::image_io::{decode_rgb8, RgbImage};
use crate::math::{Aabb, Vec3};
use crate::mesh::PolyMesh;
use crate::texexpr::{self, ExprOut, Program};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern {
    Noise,
    Cells,
    Cracks,
    Stripes,
    Rings,
    Bricks,
    Checker,
    Gradient,
    /// Always the first colour: a flat fill, mainly for layers.
    Solid,
}

impl Pattern {
    pub const NAMES: &'static str = "noise, cells, cracks, stripes, rings, bricks, checker, gradient, solid";

    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "noise" => Self::Noise,
            "cells" => Self::Cells,
            "cracks" => Self::Cracks,
            "stripes" => Self::Stripes,
            "rings" => Self::Rings,
            "bricks" => Self::Bricks,
            "checker" => Self::Checker,
            "gradient" => Self::Gradient,
            "solid" => Self::Solid,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub pattern: Pattern,
    /// Display sRGB colour ramp, from the pattern's low value to its high value.
    pub colors: Vec<[f32; 3]>,
    /// Size of one feature in model units.
    pub scale: f64,
    /// Per-axis stretch of that size.
    pub stretch: [f64; 3],
    /// How far noise bends the pattern.
    pub warp: f64,
    /// Amount of fine grain mixed into the value, 0..1.
    pub grain: f64,
    /// Surface relief depth in model units (normal map only, geometry is unchanged).
    pub bump: f64,
    /// Roughness added at the pattern's high value and removed at its low value.
    pub rough_var: f32,
    pub seed: u64,
    /// Baked image size in pixels.
    pub res: u32,
    /// Layers painted over this texture in order (see [`Layer`]). Empty for a plain texture.
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// Texture expression (see [`crate::texexpr`]). When set it overrides colour, roughness,
    /// metalness, relief and glow wherever it assigns them; unassigned outputs keep the pattern's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    /// Compiled `expr`, built on first use so each sample only evaluates it.
    #[serde(skip)]
    compiled: ExprCache,
}

/// Lazily compiled texture expression. Carries no identity of its own: equality and cloning
/// follow the `expr` string on the owning texture.
#[derive(Default)]
struct ExprCache(OnceLock<Option<Arc<Program>>>);

impl Clone for ExprCache {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl PartialEq for ExprCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for ExprCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExprCache")
    }
}

pub const PRESET_NAMES: &str =
    "wood, marble, stone, brick, tiles, concrete, rust, brushed_metal, leather, fabric, bark, grass, dirt, sand, lava, skin, camo, checker, noise";

/// A named texture plus the roughness and metalness that suit it.
pub fn preset(name: &str) -> Option<(Texture, f32, f32)> {
    use Pattern::*;
    let rgb = |v: u32| [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0];
    // pattern, colours, scale, stretch, warp, grain, bump, rough_var, roughness, metallic
    #[expect(clippy::type_complexity, reason = "one table row per preset reads best inline")]
    let (pattern, colors, scale, stretch, warp, grain, bump, rough_var, roughness, metallic): (
        Pattern, &[u32], f64, [f64; 3], f64, f64, f64, f32, f32, f32,
    ) = match name {
        "wood" => (Rings, &[0x6b4222, 0x9c6b3c, 0xb98a55], 0.12, [1.0, 1.0, 6.0], 0.35, 0.25, 0.004, 0.1, 0.55, 0.0),
        "marble" => (Stripes, &[0x6d6f78, 0xd9d7d2, 0xf2f0ec, 0xe8e6e1], 0.25, [1.0; 3], 2.2, 0.05, 0.0, 0.05, 0.18, 0.0),
        "stone" => (Noise, &[0x4d4b47, 0x7c7870, 0x9d998f], 0.35, [1.0; 3], 0.5, 0.35, 0.03, 0.1, 0.85, 0.0),
        "brick" => (Bricks, &[0xb9b0a0, 0x8e3b2a, 0xa8503a], 0.25, [1.0; 3], 0.03, 0.3, 0.02, 0.05, 0.85, 0.0),
        "tiles" => (Checker, &[0xd7d3ca, 0xbfbab0], 0.3, [1.0; 3], 0.0, 0.08, 0.004, 0.0, 0.25, 0.0),
        "concrete" => (Noise, &[0x86857f, 0x9b9a94, 0xaaa8a2], 0.6, [1.0; 3], 0.2, 0.5, 0.006, 0.08, 0.9, 0.0),
        "rust" => (Noise, &[0x5a2d18, 0x9a4a1f, 0xb5672c, 0x6f6a66], 0.3, [1.0; 3], 0.9, 0.4, 0.008, -0.25, 0.7, 0.45),
        "brushed_metal" => (Noise, &[0x8f949b, 0xb9bec5, 0xd2d6db], 0.15, [8.0, 1.0, 0.08], 0.05, 0.2, 0.001, 0.12, 0.32, 1.0),
        "leather" => (Cracks, &[0x2e170c, 0x6a3a20, 0x7a4527], 0.07, [1.0; 3], 0.4, 0.2, 0.006, -0.15, 0.6, 0.0),
        "fabric" => (Checker, &[0x2f4a6e, 0x3d5c85], 0.03, [1.0; 3], 0.15, 0.5, 0.003, 0.0, 0.95, 0.0),
        "bark" => (Cracks, &[0x1d130c, 0x4a3524, 0x6b503a], 0.18, [1.0, 1.0, 4.0], 0.7, 0.4, 0.04, 0.0, 0.95, 0.0),
        "grass" => (Noise, &[0x26401a, 0x476b2a, 0x6f8f3a], 0.25, [1.0; 3], 0.8, 0.6, 0.02, 0.0, 0.95, 0.0),
        "dirt" => (Noise, &[0x3a291a, 0x5d4430, 0x7a5f45], 0.3, [1.0; 3], 0.6, 0.55, 0.02, 0.0, 0.95, 0.0),
        "sand" => (Noise, &[0xb99a68, 0xd4b886, 0xe2caa0], 0.5, [1.0; 3], 0.4, 0.7, 0.006, 0.0, 0.95, 0.0),
        "lava" => (Cracks, &[0xffc43a, 0xd93b0b, 0x1a1210, 0x241a17], 0.3, [1.0; 3], 0.8, 0.2, 0.04, 0.0, 0.8, 0.0),
        "skin" => (Noise, &[0xc4896e, 0xd9a183, 0xe4b197], 0.12, [1.0; 3], 0.4, 0.3, 0.001, 0.05, 0.55, 0.0),
        "camo" => (Noise, &[0x2b2f1c, 0x4b5530, 0x7a7048, 0x9a8f68], 0.4, [1.0; 3], 1.2, 0.0, 0.0, 0.0, 0.9, 0.0),
        "checker" => (Checker, &[0x222222, 0xeeeeee], 0.25, [1.0; 3], 0.0, 0.0, 0.0, 0.0, 0.5, 0.0),
        "noise" => (Noise, &[0x222222, 0xdddddd], 0.3, [1.0; 3], 0.3, 0.0, 0.0, 0.0, 0.6, 0.0),
        _ => return None,
    };
    let tex = Texture {
        pattern,
        colors: colors.iter().map(|&c| rgb(c)).collect(),
        scale,
        stretch,
        warp,
        grain,
        bump,
        rough_var,
        seed: 0,
        res: 1024,
        layers: Vec::new(),
        expr: None,
        compiled: ExprCache::default(),
    };
    Some((tex, roughness, metallic))
}

fn hash(x: i64, y: i64, z: i64, seed: u64) -> f64 {
    let mut h = seed ^ 0x9E37_79B9_7F4A_7C15;
    for v in [x, y, z] {
        h = (h ^ v as u64).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        h ^= h >> 31;
    }
    (h >> 11) as f64 / (1u64 << 53) as f64
}

pub(crate) fn value_noise(p: Vec3, seed: u64) -> f64 {
    let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (tx, ty, tz) = (ease(p.x - fx), ease(p.y - fy), ease(p.z - fz));
    let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let c = |dx, dy, dz| hash(ix + dx, iy + dy, iz + dz, seed);
    lerp(
        lerp(lerp(c(0, 0, 0), c(1, 0, 0), tx), lerp(c(0, 1, 0), c(1, 1, 0), tx), ty),
        lerp(lerp(c(0, 0, 1), c(1, 0, 1), tx), lerp(c(0, 1, 1), c(1, 1, 1), tx), ty),
        tz,
    )
}

/// Four octaves of noise, 0..1, contrast-stretched so ramps use their end colours.
fn fbm(p: Vec3, seed: u64) -> f64 {
    let (mut sum, mut amp, mut freq) = (0.0, 0.5333, 1.0);
    for k in 0..4 {
        sum += value_noise(p * freq, seed.wrapping_add(k * 1013)) * amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    ((sum - 0.5) * 1.8 + 0.5).clamp(0.0, 1.0)
}

/// Distances to the two nearest feature points, and a random id for the nearest.
pub(crate) fn worley(p: Vec3, seed: u64) -> (f64, f64, f64) {
    let (ix, iy, iz) = (p.x.floor() as i64, p.y.floor() as i64, p.z.floor() as i64);
    let (mut f1, mut f2, mut id) = (9.0f64, 9.0f64, 0.0);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (x, y, z) = (ix + dx, iy + dy, iz + dz);
                let q = Vec3::new(
                    x as f64 + hash(x, y, z, seed),
                    y as f64 + hash(x, y, z, seed ^ 0xA5A5),
                    z as f64 + hash(x, y, z, seed ^ 0x5A5A),
                );
                let d = (q - p).len();
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                    id = hash(x, y, z, seed ^ 0x1234);
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    (f1, f2, id)
}

impl Texture {
    /// Colour ramp position (0..1) and relief height (0..1) at a model-space point.
    fn value(&self, p: Vec3, normal: Vec3) -> (f64, f64) {
        let size = |i: usize| (self.scale * self.stretch[i]).abs().max(1e-6);
        let mut q = Vec3::new(p.x / size(0), p.y / size(1), p.z / size(2));
        let seed = self.seed;
        if self.warp != 0.0 {
            let w = |o: f64| fbm(q * 0.9 + Vec3::new(o, o * 1.7, o * 2.3), seed ^ 0xF00D) - 0.5;
            q += Vec3::new(w(11.0), w(23.0), w(37.0)) * self.warp;
        }
        let (mut t, height) = match self.pattern {
            Pattern::Noise => {
                let v = fbm(q, seed);
                (v, v)
            }
            Pattern::Cells => {
                let (f1, _, id) = worley(q, seed);
                (id, (1.0 - f1).clamp(0.0, 1.0))
            }
            Pattern::Cracks => {
                let (f1, f2, _) = worley(q, seed);
                let edge = ((f2 - f1) * 3.0).clamp(0.0, 1.0);
                (edge, edge)
            }
            Pattern::Stripes => {
                let v = 0.5 + 0.5 * ((q.x + q.y + q.z) * std::f64::consts::TAU * 0.5).sin();
                (v.powf(0.35), v)
            }
            Pattern::Rings => {
                let r = (q.x * q.x + q.y * q.y).sqrt() + q.z * 0.15;
                let v = r.rem_euclid(1.0);
                (v, v)
            }
            Pattern::Bricks => {
                // lay courses on whichever vertical plane the face lies in; flat tops use x/y
                let (u, v) = if normal.z.abs() > 0.7 {
                    (q.x, q.y)
                } else if normal.x.abs() > normal.y.abs() {
                    (q.y, q.z)
                } else {
                    (q.x, q.z)
                };
                let row = (v * 2.0).floor();
                let col = u + if (row as i64) & 1 == 0 { 0.0 } else { 0.5 };
                let (fu, fv) = (col.rem_euclid(1.0), (v * 2.0).rem_euclid(1.0));
                if fu < 0.05 || fv < 0.1 {
                    (0.0, 0.0)
                } else {
                    (0.5 + 0.5 * hash(col.floor() as i64, row as i64, 0, seed), 1.0)
                }
            }
            Pattern::Checker => {
                let c = (q.x.floor() + q.y.floor() + q.z.floor()) as i64 & 1;
                (c as f64, c as f64)
            }
            Pattern::Gradient => {
                let v = q.z.clamp(0.0, 1.0);
                (v, 0.0)
            }
            Pattern::Solid => (0.0, 0.0),
        };
        let mut height = height;
        if self.grain > 0.0 {
            let n = value_noise(q * 17.0, seed ^ 0xBEEF) - 0.5;
            t = (t + n * self.grain * 0.6).clamp(0.0, 1.0);
            height += n * self.grain * 0.5;
        }
        (t, height)
    }

    pub fn color_at(&self, t: f64) -> [f32; 3] {
        let n = self.colors.len();
        if n == 0 {
            return [0.8; 3];
        }
        let x = t.clamp(0.0, 1.0) as f32 * (n - 1) as f32;
        let i = (x as usize).min(n.saturating_sub(2));
        let f = if n == 1 { 0.0 } else { x - i as f32 };
        let (a, b) = (self.colors[i], self.colors[(i + 1).min(n - 1)]);
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
    }

    pub fn average_color(&self) -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        for c in &self.colors {
            for k in 0..3 {
                sum[k] += c[k] / self.colors.len() as f32;
            }
        }
        sum
    }

    /// The compiled `expr`, compiled on first use. `None` when there is no expression (or it
    /// failed to compile, which the script layer reports before a texture gets here).
    fn program(&self) -> Option<&Program> {
        let src = self.expr.as_deref()?;
        self.compiled.0.get_or_init(|| texexpr::compile(src).ok().map(Arc::new)).as_deref()
    }

    /// Compiles and attaches a texture expression, reporting parse errors.
    pub fn set_expr(&mut self, src: &str) -> Result<(), String> {
        let prog = texexpr::compile(src)?;
        self.expr = Some(src.to_string());
        self.compiled = ExprCache(OnceLock::from(Some(Arc::new(prog))));
        Ok(())
    }

    /// True when the expression assigns `glow` (here or on a layer), so a bake needs an emissive map.
    pub fn writes_glow(&self) -> bool {
        self.program().is_some_and(Program::writes_glow) || self.layers.iter().any(|l| l.tex.writes_glow())
    }

    fn expr_out(&self, p: Vec3, n: Vec3, curv: f32) -> ExprOut {
        match self.program() {
            Some(prog) => prog.eval(p, n, f64::from(curv), self.seed),
            None => ExprOut::default(),
        }
    }

    /// Relief normal at `p`: the gradient of the height field, tilted off `n`. With an expression
    /// the height is in model units (gradient taken as is); otherwise `bump` scales the pattern's
    /// height. `h0` is the height at `p`. The slope is capped so sharp edges stay shaded rather
    /// than turning black.
    fn relief_normal(&self, p: Vec3, n: Vec3, curv: f32, h0: f64, from_expr: bool) -> Vec3 {
        let e = (self.scale * 0.02).max(1e-5);
        let height = |q: Vec3| {
            if from_expr {
                self.expr_out(q, n, curv).height.unwrap_or(0.0)
            } else {
                self.value(q, n).1
            }
        };
        let amount = if from_expr { 1.0 } else { self.bump };
        let grad = Vec3::new(
            height(p + Vec3::new(e, 0.0, 0.0)) - h0,
            height(p + Vec3::new(0.0, e, 0.0)) - h0,
            height(p + Vec3::new(0.0, 0.0, e)) - h0,
        ) * (amount / e);
        let tangential = grad - n * grad.dot(n);
        let len = tangential.len();
        let tangential = if len > 1.5 { tangential * (1.5 / len) } else { tangential };
        (n - tangential).normalized()
    }

    /// The texture's own look at a point, before any layer: the expression's outputs where it
    /// assigns them, the pattern's values elsewhere.
    fn base_shade(&self, p: Vec3, n: Vec3, curv: f32, mat_rough: f32, mat_metal: f32) -> Shade {
        let (t, height) = self.value(p, n);
        let ex = self.expr_out(p, n, curv);
        let bumped = match ex.height {
            Some(h) => self.relief_normal(p, n, curv, h, true),
            None if self.bump > 0.0 => self.relief_normal(p, n, curv, height, false),
            None => n,
        };
        Shade {
            color: ex.color.unwrap_or_else(|| self.color_at(t)),
            delta: bumped - n,
            rough: ex.rough.unwrap_or(mat_rough + (t as f32 - 0.5) * 2.0 * self.rough_var),
            metal: ex.metal.unwrap_or(mat_metal),
            glow: ex.glow.unwrap_or([0.0; 3]),
        }
    }
}

/// A region selector for a layer. Each returns coverage 0..1 at a surface point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Mask {
    /// Surface faces up (normal z near 1).
    Up,
    Down,
    /// Vertical walls.
    Side,
    /// Surface faces this direction.
    Dir([f64; 3]),
    /// Ramps from 0 at `low` to 1 at `high` along z (flipped when low > high).
    Height(f64, f64),
    /// Inside a ball of radius `r` around the centre.
    Sphere([f64; 3], f64),
    /// Inside an axis-aligned box.
    Boxed([f64; 3], [f64; 3]),
    /// Creases and concave areas (needs per-vertex curvature).
    Cavity,
    /// Sharp convex edges, for wear (needs per-vertex curvature).
    Edges,
    /// Irregular breakup noise at this feature size.
    Noise(f64),
}

fn ramp(x: f64, a: f64, b: f64) -> f64 {
    if (b - a).abs() < 1e-12 {
        return if x >= a { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Mask {
    /// Coverage at a surface point with normal `n` and signed mean curvature `curv`
    /// (positive on convex bulges, negative in creases). `soft` is the edge width: normal-based
    /// masks use it as a band around their threshold, spatial masks as model units.
    pub fn eval(&self, p: Vec3, n: Vec3, curv: f32, soft: f64) -> f64 {
        let s = soft.max(0.005);
        let w = s * 2.0;
        match *self {
            Mask::Up => ramp(n.z, 0.5 - w, 0.5 + w),
            Mask::Down => ramp(-n.z, 0.5 - w, 0.5 + w),
            Mask::Side => 1.0 - ramp(n.z.abs(), 0.5 - w, 0.5 + w),
            Mask::Dir(d) => ramp(n.dot(Vec3::new(d[0], d[1], d[2]).normalized()), 0.5 - w, 0.5 + w),
            Mask::Height(lo, hi) => ramp(p.z, lo, hi),
            Mask::Sphere(c, r) => 1.0 - ramp((p - Vec3::new(c[0], c[1], c[2])).len(), r - s, r + s),
            Mask::Boxed(lo, hi) => {
                let x = [p.x, p.y, p.z];
                (0..3).map(|k| ramp((x[k] - lo[k]).min(hi[k] - x[k]), -s, s)).product()
            }
            Mask::Cavity => ramp(-(curv as f64), 0.05, 0.25),
            Mask::Edges => ramp(curv as f64, 0.05, 0.25),
            Mask::Noise(scale) => ramp(fbm(p * (1.0 / scale.abs().max(1e-6)), 0x5EED), 0.5 - w, 0.5 + w),
        }
    }
}

fn default_opacity() -> f32 {
    1.0
}

fn default_soft() -> f64 {
    0.05
}

/// One paint layer over a texture: its own look, blended in where its masks cover the surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// The layer's own pattern and colours (its `layers` stay empty).
    pub tex: Texture,
    /// Strength 0..1, applied after the masks.
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    /// Roughness to blend towards where the layer covers; `None` keeps the base roughness.
    #[serde(default)]
    pub roughness: Option<f32>,
    /// Metalness to blend towards where the layer covers; `None` keeps the base metalness.
    #[serde(default)]
    pub metallic: Option<f32>,
    /// Masks, multiplied together. Empty means the whole surface.
    #[serde(default)]
    pub masks: Vec<Mask>,
    /// Edge softness of the masks.
    #[serde(default = "default_soft")]
    pub soft: f64,
    /// Flips the combined mask.
    #[serde(default)]
    pub invert: bool,
    /// When set, the layer shows this projected image instead of its own pattern (`layer("image", ...)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<Projection>,
}

impl Layer {
    /// Blend weight 0..1 at a surface point: masks multiplied, optionally inverted, times opacity.
    pub fn weight(&self, p: Vec3, n: Vec3, curv: f32) -> f64 {
        let mut m = 1.0;
        for mask in &self.masks {
            m *= mask.eval(p, n, curv, self.soft);
        }
        if self.invert {
            m = 1.0 - m;
        }
        m * self.opacity.clamp(0.0, 1.0) as f64
    }

    /// Blends this layer into `s` with weight `w` (already mask-weighted). A layer with an
    /// expression only changes the outputs it assigns; the rest of the surface shows through.
    fn apply(&self, s: &mut Shade, p: Vec3, n: Vec3, curv: f32, w: f32, mat_rough: f32) {
        let mix = |a: f32, b: f32| a + (b - a) * w;
        let mix3 = |a: [f32; 3], b: [f32; 3]| [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])];
        if self.tex.expr.is_some() {
            let ex = self.tex.expr_out(p, n, curv);
            if let Some(c) = ex.color {
                s.color = mix3(s.color, c);
            }
            if let Some(g) = ex.glow {
                s.glow = mix3(s.glow, g);
            }
            if let Some(h) = ex.height {
                let lb = self.tex.relief_normal(p, n, curv, h, true);
                s.delta = s.delta * f64::from(1.0 - w) + (lb - n) * f64::from(w);
            }
            if let Some(r) = self.roughness.or(ex.rough) {
                s.rough = mix(s.rough, r);
            }
            if let Some(m) = self.metallic.or(ex.metal) {
                s.metal = mix(s.metal, m);
            }
            return;
        }
        let (lt, lh) = self.tex.value(p, n);
        let lt = lt as f32;
        s.color = mix3(s.color, self.tex.color_at(f64::from(lt)));
        if self.tex.bump > 0.0 {
            let lb = self.tex.relief_normal(p, n, curv, lh, false);
            s.delta = s.delta * f64::from(1.0 - w) + (lb - n) * f64::from(w);
        }
        if let Some(r) = self.roughness {
            s.rough = mix(s.rough, r);
        } else if self.tex.rough_var != 0.0 {
            s.rough = mix(s.rough, mat_rough + (lt - 0.5) * 2.0 * self.tex.rough_var);
        }
        if let Some(m) = self.metallic {
            s.metal = mix(s.metal, m);
        }
    }
}

/// Image bytes of a projection, decoded at most once and shared by every clone of the layer.
pub struct ImageSource {
    pub bytes: Arc<Vec<u8>>,
    decoded: OnceLock<Result<RgbImage, String>>,
}

impl ImageSource {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes: Arc::new(bytes), decoded: OnceLock::new() }
    }

    /// The decoded pixels, decoding on first use.
    pub fn decoded(&self) -> Result<&RgbImage, &str> {
        match self.decoded.get_or_init(|| decode_rgb8(&self.bytes)) {
            Ok(img) => Ok(img),
            Err(e) => Err(e.as_str()),
        }
    }
}

impl std::fmt::Debug for ImageSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageSource").field("bytes", &self.bytes.len()).finish()
    }
}

/// Orthographic projection of an image onto a surface. The projector looks along `dir` (it points
/// into the model); the image plane is perpendicular to it, `size` model units wide, centred on
/// `center`, with `up` pointing to the top row of the image. Seen from the projector the image is
/// upright and not mirrored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Projection {
    /// File the image was read from. Kept so the layer can be described; the bytes are not serialised.
    pub path: String,
    /// Unit direction the projector points into the model.
    pub dir: [f64; 3],
    /// Unit "up" hint for the image; made perpendicular to `dir` internally.
    pub up: [f64; 3],
    pub center: [f64; 3],
    /// Image width in model units (height follows the image aspect ratio).
    pub size: f64,
    /// Project onto faces turned away from the projector too.
    #[serde(default)]
    pub backfaces: bool,
    /// Width of the fade (in cosine of the angle to the projector) at grazing faces.
    #[serde(default = "default_projection_soft")]
    pub soft: f64,
    /// Decoded image source. Absent after deserialisation, in which case the layer paints nothing.
    #[serde(skip)]
    pub source: Option<Arc<ImageSource>>,
}

fn default_projection_soft() -> f64 {
    0.2
}

impl PartialEq for Projection {
    fn eq(&self, o: &Self) -> bool {
        self.path == o.path
            && self.dir == o.dir
            && self.up == o.up
            && self.center == o.center
            && self.size == o.size
            && self.backfaces == o.backfaces
            && self.soft == o.soft
            && match (&self.source, &o.source) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Projection {
    /// Decode `bytes` (PNG or JPEG) and aim the projector along `dir`. The placement is fitted to
    /// the mesh by [`Projection::place`].
    pub fn new(path: &str, bytes: Vec<u8>, dir: [f64; 3], up: [f64; 3]) -> Result<Self, String> {
        let d = Vec3::from_array(dir);
        let u = Vec3::from_array(up);
        if !(d.is_finite() && d.len_sq() > 1e-18) {
            return Err("project must be a non-zero direction".into());
        }
        if !(u.is_finite() && u.len_sq() > 1e-18) || d.normalized().cross(u).len_sq() < 1e-12 {
            return Err("up must be a non-zero direction that is not parallel to project".into());
        }
        let source = ImageSource::new(bytes);
        source.decoded().map_err(|e| format!("image '{path}': {e}"))?;
        Ok(Self {
            path: path.to_string(),
            dir: d.normalized().to_array(),
            up: u.normalized().to_array(),
            center: [0.0; 3],
            size: 1.0,
            backfaces: false,
            soft: default_projection_soft(),
            source: Some(Arc::new(source)),
        })
    }

    /// Image right, image up (both in the image plane) and the projector direction.
    fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let d = Vec3::from_array(self.dir).normalized();
        // seen along d with `up`, the right-hand side is d x up
        let r = d.cross(Vec3::from_array(self.up)).normalized();
        let u = r.cross(d).normalized();
        (r, u, d)
    }

    /// Set the centre and width. Unset values fit the image to the vertices: centred on their
    /// bounding box, and wide enough that the whole part lies inside the image.
    pub fn place(&mut self, center: Option<[f64; 3]>, size: Option<f64>, verts: &[Vec3]) -> Result<(), String> {
        let aspect = self.aspect()?;
        let (r, u, _) = self.basis();
        let mut bounds = Aabb::empty();
        for &v in verts {
            bounds.include(v);
        }
        let c = match center {
            Some(c) => Vec3::from_array(c),
            None if bounds.is_valid() => bounds.center(),
            None => Vec3::ZERO,
        };
        let size = match size {
            Some(s) => s,
            None => {
                let (mut ex, mut ey) = (0.0f64, 0.0f64);
                for &v in verts {
                    let rel = v - c;
                    ex = ex.max(rel.dot(r).abs());
                    ey = ey.max(rel.dot(u).abs());
                }
                (2.0 * ex).max(2.0 * ey / aspect).max(1e-6)
            }
        };
        if !(size.is_finite() && size > 0.0) {
            return Err("size must be a positive number of model units".into());
        }
        self.center = c.to_array();
        self.size = size;
        Ok(())
    }

    /// Image height over width.
    fn aspect(&self) -> Result<f64, String> {
        let img = self.image()?;
        Ok(img.height as f64 / img.width.max(1) as f64)
    }

    fn image(&self) -> Result<&RgbImage, String> {
        let src = self.source.as_ref().ok_or_else(|| format!("image '{}' has no pixel data", self.path))?;
        src.decoded().map_err(|e| format!("image '{}': {e}", self.path))
    }

    /// Colour (display sRGB, 0..1) and coverage (0..1) of the image at model point `p` seen from
    /// the projector, for a surface with the smooth normal `n`. `None` when the point is outside
    /// the image or turned away from the projector.
    pub fn sample(&self, p: Vec3, n: Vec3) -> Option<([f32; 3], f32)> {
        let img = self.source.as_ref()?.decoded().ok()?;
        let (r, u, d) = self.basis();
        let rel = p - Vec3::from_array(self.center);
        let aspect = img.height as f64 / img.width.max(1) as f64;
        let height = self.size * aspect;
        let s = rel.dot(r) / self.size + 0.5;
        let t = 0.5 - rel.dot(u) / height;
        if !(0.0..1.0).contains(&s) || !(0.0..1.0).contains(&t) {
            return None;
        }
        let facing = if self.backfaces { 1.0 } else { ramp(n.dot(d * -1.0), 0.0, self.soft.max(1e-3)) };
        if facing <= 0.0 {
            return None;
        }
        let (w, h) = (img.width, img.height);
        let fx = (s * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
        let fy = (t * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (ax, ay) = (fx - x0 as f64, fy - y0 as f64);
        let px = |x: usize, y: usize, k: usize| img.rgb[(y * w + x) * 3 + k] as f64 / 255.0;
        let mut out = [0.0f32; 3];
        for (k, o) in out.iter_mut().enumerate() {
            let top = px(x0, y0, k) * (1.0 - ax) + px(x1, y0, k) * ax;
            let bottom = px(x0, y1, k) * (1.0 - ax) + px(x1, y1, k) * ax;
            *o = (top * (1.0 - ay) + bottom * ay) as f32;
        }
        Some((out, facing as f32))
    }
}

/// A connected region of an unwrapped mesh: faces joined across edges whose UVs agree.
#[derive(Debug, Clone, PartialEq)]
pub struct UvChart {
    pub faces: Vec<usize>,
    /// Summed UV-space area of the chart's faces (0..1 UV units).
    pub area: f64,
    /// Area-weighted UV centre of the chart.
    pub centre: [f32; 2],
}

/// Charts of an unwrapped mesh (faces must carry one UV per corner), largest first.
pub fn uv_charts(mesh: &PolyMesh) -> Vec<UvChart> {
    let nf = mesh.faces.len();
    let mut parent: Vec<usize> = (0..nf).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    // (min vertex, max vertex) -> (face, uv at min, uv at max) for every face edge
    type EdgeUse = (usize, [i64; 2], [i64; 2]);
    let mut edges: HashMap<(usize, usize), Vec<EdgeUse>> = HashMap::new();
    let q = |uv: [f32; 2]| [(uv[0] as f64 * 1e5).round() as i64, (uv[1] as f64 * 1e5).round() as i64];
    for (fi, f) in mesh.faces.iter().enumerate() {
        let k = f.verts.len();
        if f.uvs.len() != k {
            continue;
        }
        for i in 0..k {
            let j = (i + 1) % k;
            let (a, b) = (f.verts[i], f.verts[j]);
            if a == b {
                continue;
            }
            let (ua, ub) = (q(f.uvs[i]), q(f.uvs[j]));
            let key = (a.min(b), a.max(b));
            let (at_min, at_max) = if a < b { (ua, ub) } else { (ub, ua) };
            edges.entry(key).or_default().push((fi, at_min, at_max));
        }
    }
    for uses in edges.values() {
        for (idx, first) in uses.iter().enumerate() {
            for second in &uses[idx + 1..] {
                if first.1 == second.1 && first.2 == second.2 {
                    let (ra, rb) = (find(&mut parent, first.0), find(&mut parent, second.0));
                    if ra != rb {
                        parent[ra] = rb;
                    }
                }
            }
        }
    }
    let mut groups: HashMap<usize, UvChart> = HashMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.uvs.len() != f.verts.len() || f.verts.len() < 3 {
            continue;
        }
        let root = find(&mut parent, fi);
        let k = f.verts.len();
        // shoelace area and centroid of the UV polygon
        let (mut area2, mut cx, mut cy) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..k {
            let (p0, p1) = (f.uvs[i], f.uvs[(i + 1) % k]);
            let (x0, y0, x1, y1) = (p0[0] as f64, p0[1] as f64, p1[0] as f64, p1[1] as f64);
            let cross = x0 * y1 - x1 * y0;
            area2 += cross;
            cx += (x0 + x1) * cross;
            cy += (y0 + y1) * cross;
        }
        let face_area = (area2 * 0.5).abs();
        let chart = groups.entry(root).or_insert_with(|| UvChart { faces: Vec::new(), area: 0.0, centre: [0.0; 2] });
        chart.faces.push(fi);
        // accumulate area-weighted centroid numerator in `centre`, normalised below
        if area2.abs() > 0.0 {
            chart.centre[0] += (cx / (3.0 * area2) * face_area) as f32;
            chart.centre[1] += (cy / (3.0 * area2) * face_area) as f32;
        }
        chart.area += face_area;
    }
    let mut out: Vec<UvChart> = groups
        .into_values()
        .map(|mut c| {
            if c.area > 0.0 {
                c.centre = [(c.centre[0] as f64 / c.area) as f32, (c.centre[1] as f64 / c.area) as f32];
            }
            c
        })
        .collect();
    out.sort_by(|a, b| b.area.total_cmp(&a.area).then(a.faces[0].cmp(&b.faces[0])));
    out
}

/// Surface look at one point after the base texture and all layers.
#[derive(Debug, Clone, Copy)]
pub struct Shade {
    pub color: [f32; 3],
    /// Normal offset from the normal passed in: the final normal is `(delta + n).normalized()`.
    pub delta: Vec3,
    pub rough: f32,
    pub metal: f32,
    /// Emitted light added on top of the lit colour (zero unless an expression sets `glow`).
    pub glow: [f32; 3],
}

/// Signed mean curvature per vertex, scaled by the mesh size so the masks do not depend on units
/// or tessellation. Each edge neighbour gives a normal curvature `-2 (d . n) / |d|^2` (exactly
/// 1/radius on a circle), and the neighbours are averaged. Positive on convex bulges and edges,
/// negative in creases and concave areas.
pub fn vertex_curvature(mesh: &PolyMesh) -> Vec<f32> {
    let nv = mesh.verts.len();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &mesh.verts {
        for (k, c) in [p.x, p.y, p.z].into_iter().enumerate() {
            lo[k] = lo[k].min(c);
            hi[k] = hi[k].max(c);
        }
    }
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    if !diag.is_finite() || diag <= 0.0 {
        return vec![0.0; nv];
    }
    let scale = diag / 20.0;
    let mut nbrs: Vec<Vec<usize>> = vec![Vec::new(); nv];
    let mut normal = vec![Vec3::ZERO; nv];
    for (fi, f) in mesh.faces.iter().enumerate() {
        let k = f.verts.len();
        let fnrm = mesh.face_normal(fi);
        for i in 0..k {
            let (a, b) = (f.verts[i], f.verts[(i + 1) % k]);
            if a == b || a >= nv || b >= nv {
                continue;
            }
            nbrs[a].push(b);
            nbrs[b].push(a);
            normal[a] += fnrm;
            normal[b] += fnrm;
        }
    }
    let mut out = vec![0.0f32; nv];
    for v in 0..nv {
        let list = &mut nbrs[v];
        list.sort_unstable();
        list.dedup();
        if list.is_empty() || normal[v].len_sq() <= 0.0 {
            continue;
        }
        let nrm = normal[v].normalized();
        let p = mesh.verts[v];
        let (mut acc, mut cnt) = (0.0, 0.0);
        for &u in list.iter() {
            let d = mesh.verts[u] - p;
            let l2 = d.len_sq();
            if l2 > 1e-24 {
                acc += -2.0 * d.dot(nrm) / l2;
                cnt += 1.0;
            }
        }
        if cnt > 0.0 {
            out[v] = (acc / cnt * scale) as f32;
        }
    }
    out
}

/// True when any layer on the mesh uses a cavity or edge mask (needs [`vertex_curvature`]).
pub fn mesh_needs_curvature(mesh: &PolyMesh) -> bool {
    mesh.materials.iter().any(|m| m.texture.as_deref().is_some_and(|t| t.needs_curvature()))
}

impl Texture {
    /// Final look at a surface point: this texture, then each layer in order. Without layers the
    /// colour and normal equal [`Texture::sample`]. `mat_rough`/`mat_metal` are the material's values.
    /// `n` is the face normal (used for the relief); `mask_n` is the smooth normal that layer masks
    /// read, so mask edges follow the surface instead of the triangles.
    pub fn shade(&self, p: Vec3, n: Vec3, mask_n: Vec3, curv: f32, mat_rough: f32, mat_metal: f32) -> Shade {
        let mut s = self.base_shade(p, n, curv, mat_rough, mat_metal);
        for layer in &self.layers {
            let mut w = layer.weight(p, mask_n, curv);
            if w <= 0.0 {
                continue;
            }
            if let Some(proj) = &layer.projection {
                // a projected photo blends its colour only (no relief or pattern roughness of its own)
                let Some((c, cover)) = proj.sample(p, mask_n) else { continue };
                w *= f64::from(cover);
                let wf = w as f32;
                let mix = |a: f32, b: f32| a + (b - a) * wf;
                s.color = [mix(s.color[0], c[0]), mix(s.color[1], c[1]), mix(s.color[2], c[2])];
                if let Some(r) = layer.roughness {
                    s.rough = mix(s.rough, r);
                }
                if let Some(m) = layer.metallic {
                    s.metal = mix(s.metal, m);
                }
            } else {
                layer.apply(&mut s, p, n, curv, w as f32, mat_rough);
            }
        }
        s
    }

    /// True when a layer needs per-vertex curvature (a cavity or edge mask, or an expression that
    /// reads `curv`).
    pub fn needs_curvature(&self) -> bool {
        let expr_reads_curv = |t: &Texture| t.expr.as_deref().is_some_and(|e| e.contains("curv"));
        expr_reads_curv(self)
            || self.layers.iter().any(|l| l.masks.iter().any(|k| matches!(k, Mask::Cavity | Mask::Edges)) || expr_reads_curv(&l.tex))
    }
}

/// Baked maps for one mesh, as PNG files.
pub struct Baked {
    /// The mesh re-unwrapped so every face has its own place in the images.
    pub mesh: PolyMesh,
    pub base_color: Vec<u8>,
    /// glTF layout: green = roughness, blue = metallic.
    pub rough_metal: Vec<u8>,
    pub normal: Vec<u8>,
    /// Emissive PNG, only when a texture expression writes `glow`. Its values are relative to
    /// `emissive_strength`, so glow above 1.0 keeps its brightness.
    pub emissive: Option<Vec<u8>>,
    /// Multiplier for the emissive map (its peak glow); `1.0` when there is no emissive map.
    pub emissive_strength: f32,
}

pub fn has_textures(mesh: &PolyMesh) -> bool {
    mesh.materials.iter().any(|m| m.texture.is_some())
}

/// Bake every textured material of `mesh` into one atlas. `None` when nothing is textured.
pub fn bake(mesh: &PolyMesh) -> Result<Option<Baked>, String> {
    let Some(raw) = bake_raw(mesh)? else { return Ok(None) };
    let res = raw.res as u32;
    let png = |img: &[u8]| crate::render::encode_png_rgb(res, res, img);
    let (base_color, rough_metal, normal) = (png(&raw.base), png(&raw.rough_metal), png(&raw.normal));
    let emissive = raw.emissive.as_deref().map(png);
    Ok(Some(Baked { mesh: raw.mesh, base_color, rough_metal, normal, emissive, emissive_strength: raw.emissive_strength }))
}

/// Uncompressed RGB atlases of a bake, `res` x `res` pixels each.
pub struct RawBake {
    pub mesh: PolyMesh,
    pub res: usize,
    pub base: Vec<u8>,
    pub rough_metal: Vec<u8>,
    pub normal: Vec<u8>,
    pub emissive: Option<Vec<u8>>,
    pub emissive_strength: f32,
}

/// [`bake`] without PNG encoding.
pub fn bake_raw(mesh: &PolyMesh) -> Result<Option<RawBake>, String> {
    if !has_textures(mesh) {
        return Ok(None);
    }
    let res = mesh.materials.iter().filter_map(|m| m.texture.as_ref()).map(|t| t.res).max().unwrap_or(1024);
    let res = res.clamp(64, 4096) as usize;
    let mut out = mesh.clone();
    crate::uv::unwrap_lscm(&mut out, 66.0, 4.0 / res as f32)?;
    let (normals, offsets) = out.compute_corner_normals_flat();
    let curv_v = if mesh_needs_curvature(&out) { vertex_curvature(&out) } else { Vec::new() };

    let glow = out.materials.iter().any(|m| m.texture.as_deref().is_some_and(|t| t.writes_glow()));

    // Each triangle's image-space setup is computed once; the shading then runs over horizontal
    // row bands in parallel, each band written by exactly one worker so the output is the same
    // for any thread count.
    let mut tris: Vec<BakeTri> = Vec::with_capacity(out.faces.len() * 2);
    for (fi, f) in out.faces.iter().enumerate() {
        if f.uvs.len() != f.verts.len() {
            continue;
        }
        let Some(mat) = out.materials.get(f.mat_id as usize) else { continue };
        let face_n = out.face_normal(fi);
        for [a, b, c] in out.triangulate_face_corners(fi) {
            let uv = [a, b, c].map(|i| (f.uvs[i][0] as f64 * res as f64, (1.0 - f.uvs[i][1] as f64) * res as f64));
            let pos = [a, b, c].map(|i| out.verts[f.verts[i]]);
            let nrm = [a, b, c].map(|i| normals[offsets[fi] + i]);
            let cv = [a, b, c].map(|i| if curv_v.is_empty() { 0.0 } else { curv_v[f.verts[i]] });
            let det = (uv[1].0 - uv[0].0) * (uv[2].1 - uv[0].1) - (uv[2].0 - uv[0].0) * (uv[1].1 - uv[0].1);
            if det.abs() < 1e-12 {
                continue;
            }
            // tangent frame matching the flipped V of the image
            let (e1, e2) = (pos[1] - pos[0], pos[2] - pos[0]);
            let (du1, dv1) = (uv[1].0 - uv[0].0, uv[0].1 - uv[1].1);
            let (du2, dv2) = (uv[2].0 - uv[0].0, uv[0].1 - uv[2].1);
            let uv_det = du1 * dv2 - du2 * dv1;
            let tangent = ((e1 * dv2 - e2 * dv1) * (1.0 / uv_det)).normalized();
            let bitangent = ((e2 * du1 - e1 * du2) * (1.0 / uv_det)).normalized();
            let bounds = [
                uv.iter().map(|p| p.0).fold(f64::MAX, f64::min).floor().max(0.0) as usize,
                uv.iter().map(|p| p.0).fold(f64::MIN, f64::max).ceil().min(res as f64) as usize,
                uv.iter().map(|p| p.1).fold(f64::MAX, f64::min).floor().max(0.0) as usize,
                uv.iter().map(|p| p.1).fold(f64::MIN, f64::max).ceil().min(res as f64) as usize,
            ];
            tris.push(BakeTri { mat, face_n, uv, pos, nrm, cv, det, tangent, bitangent, bounds });
        }
    }

    let mut base = vec![0u8; res * res * 3];
    let mut rm = vec![0u8; res * res * 3];
    let mut nm = vec![0u8; res * res * 3];
    // glow is kept unclamped until the end so it can be normalised to its peak
    let mut em = vec![0f32; res * res * 3];
    let mut filled = vec![false; res * res];
    {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 16);
        let band_rows = res.div_ceil(threads * 4).max(1);
        let band_px = band_rows * res;
        let bands: Vec<BakeBand> = base
            .chunks_mut(band_px * 3)
            .zip(rm.chunks_mut(band_px * 3))
            .zip(nm.chunks_mut(band_px * 3))
            .zip(em.chunks_mut(band_px * 3))
            .zip(filled.chunks_mut(band_px))
            .enumerate()
            .map(|(k, ((((base, rm), nm), em), filled))| BakeBand {
                y0: k * band_rows,
                y1: ((k + 1) * band_rows).min(res),
                base,
                rm,
                nm,
                em,
                filled,
            })
            .collect();
        if threads <= 1 || cfg!(target_arch = "wasm32") {
            // WebAssembly has no threads: bake on this one
            for mut band in bands {
                shade_band(&mut band, &tris, res, glow);
            }
        } else {
            let queue = std::sync::Mutex::new(bands);
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| loop {
                        let next = queue.lock().ok().and_then(|mut q| q.pop());
                        let Some(mut band) = next else { break };
                        shade_band(&mut band, &tris, res, glow);
                    });
                }
            });
        }
    }
    let mut images: Vec<&mut Vec<u8>> = vec![&mut base, &mut rm, &mut nm];
    let mut em_filled = filled.clone();
    dilate(&mut images, &mut filled, res, 4);
    let (emissive, emissive_strength) = if glow {
        dilate(&mut [&mut em], &mut em_filled, res, 4);
        // Normalise to the peak glow and carry the peak as the emissive strength, so bright
        // lava keeps its brightness instead of clipping at 1.0.
        let peak = em.iter().copied().fold(0.0f32, f32::max);
        let strength = if peak > 0.0 { peak } else { 1.0 };
        let bytes: Vec<u8> = em.iter().map(|&v| ((v / strength).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect();
        (Some(bytes), strength)
    } else {
        (None, 1.0)
    };
    Ok(Some(RawBake { mesh: out, res, base, rough_metal: rm, normal: nm, emissive, emissive_strength }))
}

/// One triangle of a bake, set up in image space.
struct BakeTri<'a> {
    mat: &'a crate::mesh::Material,
    face_n: Vec3,
    /// Corner positions in image pixels (y down).
    uv: [(f64, f64); 3],
    pos: [Vec3; 3],
    nrm: [Vec3; 3],
    cv: [f32; 3],
    det: f64,
    tangent: Vec3,
    bitangent: Vec3,
    /// Pixel bounds: x start, x end, y start, y end (both exclusive).
    bounds: [usize; 4],
}

/// A band of image rows, written by one worker. Rows `y0..y1` of every atlas.
struct BakeBand<'a> {
    y0: usize,
    y1: usize,
    base: &'a mut [u8],
    rm: &'a mut [u8],
    nm: &'a mut [u8],
    em: &'a mut [f32],
    filled: &'a mut [bool],
}

/// Shades every texel of `tris` that falls inside `band`.
fn shade_band(band: &mut BakeBand, tris: &[BakeTri], res: usize, glow: bool) {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    for t in tris {
        let [x0, x1, ty0, ty1] = t.bounds;
        for y in ty0.max(band.y0)..ty1.min(band.y1) {
            for x in x0..x1 {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let uv = t.uv;
                let w1 = ((px - uv[0].0) * (uv[2].1 - uv[0].1) - (uv[2].0 - uv[0].0) * (py - uv[0].1)) / t.det;
                let w2 = ((uv[1].0 - uv[0].0) * (py - uv[0].1) - (px - uv[0].0) * (uv[1].1 - uv[0].1)) / t.det;
                let w0 = 1.0 - w1 - w2;
                if w0 < -0.01 || w1 < -0.01 || w2 < -0.01 {
                    continue;
                }
                let p = t.pos[0] * w0 + t.pos[1] * w1 + t.pos[2] * w2;
                let n = (t.nrm[0] * w0 + t.nrm[1] * w1 + t.nrm[2] * w2).normalized();
                let (color, rough, metal, bumped, lit) = match &t.mat.texture {
                    Some(tex) => {
                        let n_face = if t.face_n.len_sq() > 0.0 { t.face_n } else { n };
                        let curv = (f64::from(t.cv[0]) * w0 + f64::from(t.cv[1]) * w1 + f64::from(t.cv[2]) * w2) as f32;
                        let s = tex.shade(p, n_face, n, curv, t.mat.roughness, t.mat.metallic);
                        (s.color, s.rough.clamp(0.02, 1.0), s.metal, (s.delta + n).normalized(), s.glow)
                    }
                    None => {
                        let c = t.mat.color;
                        ([c[0], c[1], c[2]], t.mat.roughness, t.mat.metallic, n, [0.0; 3])
                    }
                };
                let local = (y - band.y0) * res + x;
                let i = local * 3;
                band.base[i..i + 3].copy_from_slice(&[byte(color[0]), byte(color[1]), byte(color[2])]);
                if glow {
                    band.em[i..i + 3].copy_from_slice(&[lit[0].max(0.0), lit[1].max(0.0), lit[2].max(0.0)]);
                }
                band.rm[i..i + 3].copy_from_slice(&[255, byte(rough), byte(metal)]);
                let ts = Vec3::new(bumped.dot(t.tangent), bumped.dot(t.bitangent), bumped.dot(n).max(0.05)).normalized();
                let half = |v: f64| byte(v as f32 * 0.5 + 0.5);
                band.nm[i..i + 3].copy_from_slice(&[half(ts.x), half(ts.y), half(ts.z)]);
                band.filled[local] = true;
            }
        }
    }
}

/// Grow each chart outwards so filtering at its edge never picks up empty pixels.
fn dilate<T: Copy>(images: &mut [&mut Vec<T>], filled: &mut [bool], res: usize, passes: usize) {
    for _ in 0..passes {
        let before = filled.to_vec();
        for y in 0..res {
            for x in 0..res {
                let i = y * res + x;
                if before[i] {
                    continue;
                }
                let from = [
                    (x > 0).then(|| i - 1),
                    (x + 1 < res).then(|| i + 1),
                    (y > 0).then(|| i - res),
                    (y + 1 < res).then(|| i + res),
                ]
                .into_iter()
                .flatten()
                .find(|&j| before[j]);
                if let Some(j) = from {
                    for img in images.iter_mut() {
                        img.copy_within(j * 3..j * 3 + 3, i * 3);
                    }
                    filled[i] = true;
                }
            }
        }
    }
}
