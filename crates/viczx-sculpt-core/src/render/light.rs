//! Preview lighting: a sky hemisphere, one warm sun with a PCF shadow map, a GGX-style
//! specular term with a sky reflection for metals, and filmic (ACES-like) sRGB output.
//!
//! Everything is computed in linear light. Material colours are display sRGB and are
//! converted once when the triangles are gathered.

use crate::math::Vec3;
use std::f64::consts::PI;

/// Soft blue-white sky seen from above (linear).
const SKY: [f32; 3] = [0.70, 0.80, 0.98];
/// Warm bounce light from below (linear).
const GROUND: [f32; 3] = [0.42, 0.33, 0.25];
/// Warm key light colour.
const SUN: [f32; 3] = [1.0, 0.93, 0.80];
/// Sun irradiance scale. Diffuse white at normal incidence is `albedo * SUN_I`.
const SUN_I: f32 = 2.2;
/// Sky irradiance scale for diffuse ambient.
const SKY_I: f32 = 0.9;
/// Shadow map resolution (texels per side).
/// Shadow map size: about twice the view's pixel size (sharp enough, cheap for small views), 256..=2048.
pub(super) fn shadow_res_for(view_px: usize) -> usize {
    (view_px * 2).next_power_of_two().clamp(256, 2048)
}

/// Display sRGB channel (0..=1) to linear light.
pub(super) fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// Environment radiance arriving from world direction `n` (Z up): sky above, bounce below.
pub(super) fn sky_radiance(n: Vec3) -> [f32; 3] {
    lerp3(GROUND, SKY, (0.5 + 0.5 * n.z).clamp(0.0, 1.0) as f32)
}

/// Environment seen in mirror reflections: a dark warm floor and a bright sky with a sharp horizon,
/// which is what makes polished metal read as metal.
const ENV_GROUND: [f32; 3] = [0.10, 0.08, 0.06];
/// Neutral white sky for mirror reflections: a blue sky tints gold and brass olive.
const ENV_SKY: [f32; 3] = [0.92, 0.92, 0.94];

/// Radiance of the reflected environment along direction `r` (Z up).
fn env_radiance(r: Vec3) -> [f32; 3] {
    let t = (((r.z as f32) + 0.02) / 0.17).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    lerp3(ENV_GROUND, ENV_SKY, t)
}

/// Filmic tone map (Narkowicz ACES fit) and sRGB encode. Output is `0..=255` per channel.
pub(super) fn display(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| {
        let x = x.max(0.0);
        let t = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
        let e = if t <= 0.003_130_8 { 12.92 * t } else { 1.055 * t.powf(1.0 / 2.4) - 0.055 };
        (e * 255.0).clamp(0.0, 255.0)
    })
}

/// Material response used by [`Lights::shade`]. `albedo` and `emissive` are linear.
#[derive(Clone, Copy)]
pub(super) struct Surface {
    pub albedo: [f32; 3],
    pub metal: f32,
    pub rough: f32,
    pub coat: f32,
    pub sheen: [f32; 3],
    pub emissive: [f32; 3],
}

/// Sun shadow map: orthographic depth of the nearest opaque surface seen from the sun,
/// covering the scene's bounding sphere. `depth` holds signed distance along `dir`
/// (towards the sun); larger means closer to the light.
pub(super) struct ShadowMap {
    res: usize,
    center: Vec3,
    radius: f64,
    right: Vec3,
    up: Vec3,
    dir: Vec3,
    depth: Vec<f32>,
}

impl ShadowMap {
    /// Rasterise `casters` (vertex index triples) into a `res` x `res` map seen along `dir`.
    pub(super) fn build(verts: &[Vec3], casters: &[[usize; 3]], dir: Vec3, center: Vec3, radius: f64, res: usize) -> Self {
        let hint = if dir.z.abs() > 0.99 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, 1.0) };
        let right = hint.cross(dir).normalized();
        let up = dir.cross(right).normalized();
        let mut depth = vec![f32::NEG_INFINITY; res * res];
        let scale = res as f64 / (2.0 * radius);
        let to_tex = |p: Vec3| -> [f64; 3] {
            let rel = p - center;
            [(rel.dot(right) + radius) * scale, (rel.dot(up) + radius) * scale, rel.dot(dir)]
        };
        let max_i = (res - 1) as f64;
        for tri in casters {
            let t = *tri;
            let [a, b, c] = t.map(|v| to_tex(verts[v]));
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if area.abs() < 1e-12 {
                continue;
            }
            let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0);
            let x1 = a[0].max(b[0]).max(c[0]).ceil().min(max_i);
            let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0);
            let y1 = a[1].max(b[1]).max(c[1]).ceil().min(max_i);
            if x0 > x1 || y0 > y1 {
                continue;
            }
            for py in y0 as usize..=y1 as usize {
                let cy = py as f64 + 0.5;
                // Each barycentric weight is linear in x along this row: w = k + m * x. Intersect the
                // three half-lines where w >= 0 to get the exact covered span, instead of scanning the
                // whole bounding box (long thin triangles would cover most of the map otherwise).
                let k1 = (-a[0] * (c[1] - a[1]) - (c[0] - a[0]) * (cy - a[1])) / area;
                let m1 = (c[1] - a[1]) / area;
                let k2 = ((b[0] - a[0]) * (cy - a[1]) + a[0] * (b[1] - a[1])) / area;
                let m2 = -(b[1] - a[1]) / area;
                let (k0, m0) = (1.0 - k1 - k2, -m1 - m2);
                let (mut lo, mut hi) = (x0 + 0.5, x1 + 0.5);
                for (k, m) in [(k0, m0), (k1, m1), (k2, m2)] {
                    if m.abs() < 1e-15 {
                        if k < -1e-9 {
                            hi = lo - 1.0;
                        }
                    } else if m > 0.0 {
                        lo = lo.max((-1e-9 - k) / m);
                    } else {
                        hi = hi.min((-1e-9 - k) / m);
                    }
                }
                if lo > hi {
                    continue;
                }
                let sx = ((lo - 0.5).ceil().max(x0)) as usize;
                let ex = ((hi - 0.5).floor().min(x1)) as usize;
                for px in sx..=ex.max(sx) {
                    let cx = px as f64 + 0.5;
                    let w1 = k1 + m1 * cx;
                    let w2 = k2 + m2 * cx;
                    let w0 = 1.0 - w1 - w2;
                    if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                        continue;
                    }
                    let d = (w0 * a[2] + w1 * b[2] + w2 * c[2]) as f32;
                    let idx = py * res + px;
                    if d > depth[idx] {
                        depth[idx] = d;
                    }
                }
            }
        }
        Self { res, center, radius, right, up, dir, depth }
    }

    /// Bilinearly filtered 2x2 PCF: the fraction at `p` (normal `n`, `ndl` = n.dot(sun) > 0).
    /// The bias scales with the texel footprint and the slope, so flat surfaces do not acne.
    pub(super) fn lit(&self, p: Vec3, n: Vec3, ndl: f64) -> f32 {
        let cos = ndl.clamp(0.05, 1.0);
        let tan = (1.0 - cos * cos).max(0.0).sqrt() / cos;
        let texel = 2.0 * self.radius / self.res as f64;
        let q = p + n * (texel * 1.5);
        let bias = texel * (0.8 + 1.2 * tan.min(4.0));
        let rel = q - self.center;
        let scale = self.res as f64 / (2.0 * self.radius);
        let gx = (rel.dot(self.right) + self.radius) * scale;
        let gy = (rel.dot(self.up) + self.radius) * scale;
        let d = rel.dot(self.dir);
        let res = self.res as i64;
        let (ix, iy) = (gx.floor() as i64, gy.floor() as i64);
        if ix < 1 || iy < 1 || ix + 2 >= res || iy + 2 >= res {
            return 1.0;
        }
        // 2x2 comparisons blended bilinearly: soft edges at a quarter of the cost of a 4x4 kernel
        let (bx, by) = (if gx - ix as f64 >= 0.5 { ix } else { ix - 1 }, if gy - iy as f64 >= 0.5 { iy } else { iy - 1 });
        let (fx, fy) = (((gx - 0.5) - bx as f64) as f32, ((gy - 0.5) - by as f64) as f32);
        let sees = |x: i64, y: i64| -> f32 {
            if f64::from(self.depth[(y * res + x) as usize]) <= d + bias { 1.0 } else { 0.0 }
        };
        let top = sees(bx, by) * (1.0 - fx) + sees(bx + 1, by) * fx;
        let bottom = sees(bx, by + 1) * (1.0 - fx) + sees(bx + 1, by + 1) * fx;
        top * (1.0 - fy) + bottom * fy
    }
}

/// Everything needed to light one view: the sun direction, its shadow map, and the eye.
pub(super) struct Lights {
    /// Unit vector from the scene towards the sun.
    pub sun: Vec3,
    pub shadow: ShadowMap,
    /// Eye position for perspective views; `None` for orthographic views.
    pub eye: Option<Vec3>,
    /// Unit vector from the scene towards the viewer for orthographic views.
    pub back: Vec3,
}

impl Lights {
    /// Unit vector from `p` towards the viewer.
    pub(super) fn view_dir(&self, p: Vec3) -> Vec3 {
        match self.eye {
            Some(e) => (e - p).normalized(),
            None => self.back,
        }
    }

    /// Linear radiance leaving a surface at `p` with unit normal `n` (already facing the viewer `v`).
    pub(super) fn shade(&self, p: Vec3, n: Vec3, v: Vec3, s: &Surface) -> [f32; 3] {
        self.shade_lit(n, v, s, self.sun_visibility(p, n))
    }

    /// How much of the sun reaches `p` with normal `n` (0 in shadow or facing away, 1 fully lit).
    pub(super) fn sun_visibility(&self, p: Vec3, n: Vec3) -> f32 {
        let ndl = n.dot(self.sun);
        if ndl > 0.0 { self.shadow.lit(p, n, ndl) } else { 0.0 }
    }

    /// Radiance split into what does not depend on the sun's visibility and what scales with it:
    /// `shade = base + visibility * sun`. Lets the rasteriser light a triangle once per corner and
    /// only look up the shadow per pixel.
    pub(super) fn shade_parts(&self, n: Vec3, v: Vec3, s: &Surface) -> ([f32; 3], [f32; 3]) {
        let base = self.shade_lit(n, v, s, 0.0);
        let full = self.shade_lit(n, v, s, 1.0);
        (base, [full[0] - base[0], full[1] - base[1], full[2] - base[2]])
    }

    fn shade_lit(&self, n: Vec3, v: Vec3, s: &Surface, lit: f32) -> [f32; 3] {
        let ndl_raw = n.dot(self.sun);
        let ndl = ndl_raw.max(0.0) as f32;
        let ndv = n.dot(v).clamp(1e-3, 1.0) as f32;
        let h = (self.sun + v).normalized();
        let ndh = n.dot(h).clamp(0.0, 1.0);
        let vdh = v.dot(h).clamp(0.0, 1.0) as f32;

        let rough = s.rough.clamp(0.04, 1.0);
        let a = f64::from((rough * rough).max(0.02));
        let a2 = a * a;
        let dd = ndh * ndh * (a2 - 1.0) + 1.0;
        let d_ggx = (a2 / (PI * dd * dd)) as f32;
        let k = (rough + 1.0) * (rough + 1.0) / 8.0;
        let g = (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k));

        let metal = s.metal.clamp(0.0, 1.0);
        let f0 = [0, 1, 2].map(|c| 0.04 * (1.0 - metal) + s.albedo[c] * metal);
        let fv = (1.0 - vdh).powi(5);
        let fe = (1.0 - ndv).powi(5);
        let sky_n = sky_radiance(n);
        let r = (n * (2.0 * n.dot(v)) - v).normalized();
        let env_r = env_radiance(r);
        let rv = rough;
        let env = lerp3(env_r, lerp3(ENV_GROUND, ENV_SKY, 0.6), rv);
        let kd = 1.0 - metal;
        let sun_e = PI as f32 * SUN_I * lit;
        let mut out = [0.0f32; 3];
        for c in 0..3 {
            let fresnel = f0[c] + (1.0 - f0[c]) * fv;
            let spec_sun = d_ggx * g * fresnel / (4.0 * ndv * ndl.max(1e-3)) * ndl * sun_e * SUN[c];
            let diffuse = s.albedo[c] * kd * (ndl * SUN_I * lit * SUN[c] + sky_n[c] * SKY_I);
            let f_env = f0[c] + (f32::max(1.0 - rv, f0[c]) - f0[c]) * fe;
            let spec_env = env[c] * f_env;
            let coat = s.coat * 0.5 * env_r[c] * (0.04 + 0.96 * fe);
            let sheen = s.sheen[c] * fe * 0.6 * sky_n[c];
            out[c] = diffuse + spec_sun + spec_env + coat + sheen + s.emissive[c];
        }
        out
    }
}
