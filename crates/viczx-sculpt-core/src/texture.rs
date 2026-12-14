//! Procedural textures added by viczx-sculpt. A texture is a function of 3D position, so it has no
//! seams and no stretching: the preview renderer evaluates it per pixel and GLB export bakes it
//! into base colour, roughness/metallic and normal maps.

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use serde::{Deserialize, Serialize};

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
}

impl Pattern {
    pub const NAMES: &'static str = "noise, cells, cracks, stripes, rings, bricks, checker, gradient";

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

fn value_noise(p: Vec3, seed: u64) -> f64 {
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
fn worley(p: Vec3, seed: u64) -> (f64, f64, f64) {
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

    /// Display colour, ramp position and bumped normal at a surface point with normal `n`.
    pub fn sample(&self, p: Vec3, n: Vec3) -> ([f32; 3], f32, Vec3) {
        let (t, h) = self.value(p, n);
        let mut bumped = n;
        if self.bump > 0.0 {
            let e = (self.scale * 0.02).max(1e-5);
            let grad = Vec3::new(
                self.value(p + Vec3::new(e, 0.0, 0.0), n).1 - h,
                self.value(p + Vec3::new(0.0, e, 0.0), n).1 - h,
                self.value(p + Vec3::new(0.0, 0.0, e), n).1 - h,
            ) * (self.bump / e);
            let tangential = grad - n * grad.dot(n);
            let len = tangential.len();
            // cap the slope so sharp pattern edges stay shaded rather than turning black
            let tangential = if len > 1.5 { tangential * (1.5 / len) } else { tangential };
            bumped = (n - tangential).normalized();
        }
        (self.color_at(t), t as f32, bumped)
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
}

pub fn has_textures(mesh: &PolyMesh) -> bool {
    mesh.materials.iter().any(|m| m.texture.is_some())
}

/// Bake every textured material of `mesh` into one atlas. `None` when nothing is textured.
pub fn bake(mesh: &PolyMesh) -> Result<Option<Baked>, String> {
    if !has_textures(mesh) {
        return Ok(None);
    }
    let res = mesh.materials.iter().filter_map(|m| m.texture.as_ref()).map(|t| t.res).max().unwrap_or(1024);
    let res = res.clamp(64, 4096) as usize;
    let mut out = mesh.clone();
    crate::uv::unwrap_lscm(&mut out, 66.0, 4.0 / res as f32)?;
    let (normals, offsets) = out.compute_corner_normals_flat();

    let mut base = vec![0u8; res * res * 3];
    let mut rm = vec![0u8; res * res * 3];
    let mut nm = vec![0u8; res * res * 3];
    let mut filled = vec![false; res * res];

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

            let lo_x = uv.iter().map(|p| p.0).fold(f64::MAX, f64::min).floor().max(0.0) as usize;
            let hi_x = uv.iter().map(|p| p.0).fold(f64::MIN, f64::max).ceil().min(res as f64) as usize;
            let lo_y = uv.iter().map(|p| p.1).fold(f64::MAX, f64::min).floor().max(0.0) as usize;
            let hi_y = uv.iter().map(|p| p.1).fold(f64::MIN, f64::max).ceil().min(res as f64) as usize;
            for y in lo_y..hi_y {
                for x in lo_x..hi_x {
                    let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                    let w1 = ((px - uv[0].0) * (uv[2].1 - uv[0].1) - (uv[2].0 - uv[0].0) * (py - uv[0].1)) / det;
                    let w2 = ((uv[1].0 - uv[0].0) * (py - uv[0].1) - (px - uv[0].0) * (uv[1].1 - uv[0].1)) / det;
                    let w0 = 1.0 - w1 - w2;
                    if w0 < -0.01 || w1 < -0.01 || w2 < -0.01 {
                        continue;
                    }
                    let p = pos[0] * w0 + pos[1] * w1 + pos[2] * w2;
                    let n = (nrm[0] * w0 + nrm[1] * w1 + nrm[2] * w2).normalized();
                    let (color, rough, metal, bumped) = match &mat.texture {
                        Some(tex) => {
                            let n_face = if face_n.len_sq() > 0.0 { face_n } else { n };
                            let (color, t, bumped) = tex.sample(p, n_face);
                            let rough = (mat.roughness + (t - 0.5) * 2.0 * tex.rough_var).clamp(0.02, 1.0);
                            (color, rough, mat.metallic, (bumped - n_face + n).normalized())
                        }
                        None => ([mat.color[0], mat.color[1], mat.color[2]], mat.roughness, mat.metallic, n),
                    };
                    let i = (y * res + x) * 3;
                    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    base[i..i + 3].copy_from_slice(&[byte(color[0]), byte(color[1]), byte(color[2])]);
                    rm[i..i + 3].copy_from_slice(&[255, byte(rough), byte(metal)]);
                    let ts = Vec3::new(bumped.dot(tangent), bumped.dot(bitangent), bumped.dot(n).max(0.05)).normalized();
                    let half = |v: f64| byte(v as f32 * 0.5 + 0.5);
                    nm[i..i + 3].copy_from_slice(&[half(ts.x), half(ts.y), half(ts.z)]);
                    filled[y * res + x] = true;
                }
            }
        }
    }
    dilate(&mut [&mut base, &mut rm, &mut nm], &mut filled, res, 4);
    let png = |img: &[u8]| crate::render::encode_png_rgb(res as u32, res as u32, img);
    let (base_color, rough_metal, normal) = (png(&base), png(&rm), png(&nm));
    Ok(Some(Baked { mesh: out, base_color, rough_metal, normal }))
}

/// Grow each chart outwards so filtering at its edge never picks up empty pixels.
fn dilate(images: &mut [&mut Vec<u8>], filled: &mut [bool], res: usize, passes: usize) {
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
