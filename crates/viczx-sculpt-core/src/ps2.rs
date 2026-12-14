//! Game-asset operations added by viczx-sculpt (2026): noise displacement, triangle budgets, box UVs,
//! and rock, terrain and stair primitives. All are deterministic for a given seed.

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use crate::{ops, primitives};
use smallvec::{smallvec, SmallVec};

fn hash(x: i64, y: i64, z: i64, seed: u64) -> f64 {
    let mut h = seed ^ 0x9E37_79B9_7F4A_7C15;
    for v in [x, y, z] {
        h = (h ^ v as u64).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        h ^= h >> 31;
    }
    (h % 2_000_001) as f64 / 1_000_000.0 - 1.0
}

/// Smooth value noise in -1..1.
fn noise(p: Vec3, seed: u64) -> f64 {
    let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let (tx, ty, tz) = (smooth(p.x - fx), smooth(p.y - fy), smooth(p.z - fz));
    let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let corner = |dx: i64, dy: i64, dz: i64| hash(ix + dx, iy + dy, iz + dz, seed);
    let x00 = lerp(corner(0, 0, 0), corner(1, 0, 0), tx);
    let x10 = lerp(corner(0, 1, 0), corner(1, 1, 0), tx);
    let x01 = lerp(corner(0, 0, 1), corner(1, 0, 1), tx);
    let x11 = lerp(corner(0, 1, 1), corner(1, 1, 1), tx);
    lerp(lerp(x00, x10, ty), lerp(x01, x11, ty), tz)
}

/// Layered noise, roughly -1..1.
fn fbm(p: Vec3, seed: u64, octaves: usize) -> f64 {
    let (mut sum, mut amp, mut norm, mut freq) = (0.0, 1.0, 0.0, 1.0);
    for k in 0..octaves.clamp(1, 8) {
        sum += noise(p * freq, seed.wrapping_add(k as u64 * 1013)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

fn face_normal(mesh: &PolyMesh, verts: &[usize]) -> Vec3 {
    let mut n = Vec3::ZERO;
    for i in 0..verts.len() {
        let a = mesh.verts[verts[i]];
        let b = mesh.verts[verts[(i + 1) % verts.len()]];
        n += a.cross(b);
    }
    n
}

/// Split every polygon into triangles (fan), carrying per-corner UVs and colours.
pub fn triangulate(mesh: &PolyMesh) -> PolyMesh {
    let mut out = mesh.clone();
    out.faces.clear();
    for face in &mesh.faces {
        let n = face.verts.len();
        if n <= 3 {
            out.faces.push(face.clone());
            continue;
        }
        for k in 1..n - 1 {
            let mut tri = face.clone();
            tri.verts = smallvec![face.verts[0], face.verts[k], face.verts[k + 1]];
            if face.uvs.len() == n {
                tri.uvs = vec![face.uvs[0], face.uvs[k], face.uvs[k + 1]];
            }
            if face.colors.len() == n {
                tri.colors = vec![face.colors[0], face.colors[k], face.colors[k + 1]];
            }
            out.faces.push(tri);
        }
    }
    out
}

/// Push vertices along their normals by layered noise. `scale` is the size of the largest bumps.
pub fn displace(mesh: &PolyMesh, amp: f64, scale: f64, seed: u64, octaves: usize) -> Result<PolyMesh, String> {
    if !amp.is_finite() || !scale.is_finite() || scale <= 1e-9 {
        return Err("displace needs a finite amp and a positive scale".into());
    }
    let mut out = triangulate(mesh);
    let mut normals = vec![Vec3::ZERO; out.verts.len()];
    for face in &out.faces {
        let n = face_normal(&out, &face.verts);
        for &v in &face.verts {
            normals[v] += n;
        }
    }
    for (v, n) in out.verts.iter_mut().zip(normals) {
        let d = fbm(*v / scale, seed, octaves) * amp;
        *v += n.normalized() * d;
    }
    // displaced faces no longer lie on their original planes or cylinders
    for face in &mut out.faces {
        face.surface = None;
    }
    out.surfaces.clear();
    Ok(out)
}

/// Reduce to at most about `tris` triangles; meshes already inside the budget are only triangulated.
pub fn budget(mesh: &PolyMesh, tris: usize, op_id: u32) -> Result<PolyMesh, String> {
    let out = triangulate(mesh);
    let target = tris.max(4);
    if out.faces.len() <= target {
        return Ok(out);
    }
    let ratio = target as f64 / out.faces.len() as f64;
    ops::decimate_mesh(&out, ratio, Some(target), op_id)
}

/// Texture coordinates from the three world axes, one repeat every `scale` units (for tiling textures).
pub fn uv_box(mesh: &PolyMesh, scale: f64) -> Result<PolyMesh, String> {
    if !scale.is_finite() || scale <= 1e-9 {
        return Err("uv_box needs a positive scale".into());
    }
    let mut out = mesh.clone();
    for i in 0..out.faces.len() {
        let verts: SmallVec<[usize; 4]> = out.faces[i].verts.clone();
        let n = face_normal(&out, &verts);
        let (ax, ay, az) = (n.x.abs(), n.y.abs(), n.z.abs());
        out.faces[i].uvs = verts
            .iter()
            .map(|&v| {
                let p = out.verts[v];
                let (u, w) = if ax >= ay && ax >= az {
                    (p.y, p.z)
                } else if ay >= az {
                    (p.x, p.z)
                } else {
                    (p.x, p.y)
                };
                [(u / scale) as f32, (w / scale) as f32]
            })
            .collect();
    }
    Ok(out)
}

/// A boulder: a lumpy, slightly flattened ball.
pub fn make_rock(radius: f64, segs: usize, seed: u64, rough: f64, op_id: u32) -> Result<PolyMesh, String> {
    if !radius.is_finite() || radius <= 1e-9 {
        return Err("rock needs a positive radius".into());
    }
    let segs = segs.clamp(5, 48);
    let ball = primitives::make_sphere(radius, segs, (segs * 2 / 3).max(4), op_id);
    let mut m = displace(&ball, radius * rough.clamp(0.0, 0.8), radius * 0.9, seed, 3)?;
    for v in &mut m.verts {
        v.z *= 0.72;
    }
    Ok(m)
}

/// A closed block of land: a noisy top over a flat base `base` units below zero.
#[expect(clippy::too_many_arguments, reason = "mirrors the terrain() script arguments one to one")]
pub fn make_terrain(sx: f64, sy: f64, height: f64, nx: usize, ny: usize, seed: u64, base: f64, op_id: u32) -> Result<PolyMesh, String> {
    if !(sx > 0.0 && sy > 0.0 && height >= 0.0 && base > 0.0) {
        return Err("terrain needs positive sx, sy and base, and height of zero or more".into());
    }
    let (nx, ny) = (nx.clamp(2, 200), ny.clamp(2, 200));
    let mut m = PolyMesh::new();
    let feature = sx.max(sy) / 4.0;
    let mut top = vec![0usize; (nx + 1) * (ny + 1)];
    for j in 0..=ny {
        for i in 0..=nx {
            let x = sx * (i as f64 / nx as f64 - 0.5);
            let y = sy * (j as f64 / ny as f64 - 0.5);
            let h = (fbm(Vec3::new(x / feature, y / feature, 0.37), seed, 5) * 0.5 + 0.5) * height;
            top[j * (nx + 1) + i] = m.add_vert(Vec3::new(x, y, h.max(-base * 0.5)));
        }
    }
    let at = |i: usize, j: usize| top[j * (nx + 1) + i];
    for j in 0..ny {
        for i in 0..nx {
            m.add_face(smallvec![at(i, j), at(i + 1, j), at(i + 1, j + 1)], op_id, Some("top"));
            m.add_face(smallvec![at(i, j), at(i + 1, j + 1), at(i, j + 1)], op_id, Some("top"));
        }
    }
    // boundary ring, counter-clockwise seen from above
    let mut ring: Vec<usize> = (0..nx).map(|i| at(i, 0)).collect();
    ring.extend((0..ny).map(|j| at(nx, j)));
    ring.extend((0..nx).map(|i| at(nx - i, ny)));
    ring.extend((0..ny).map(|j| at(0, ny - j)));
    let low: Vec<usize> = ring
        .iter()
        .map(|&v| {
            let p = m.verts[v];
            m.add_vert(Vec3::new(p.x, p.y, -base))
        })
        .collect();
    let centre = m.add_vert(Vec3::new(0.0, 0.0, -base));
    for k in 0..ring.len() {
        let next = (k + 1) % ring.len();
        m.add_face(smallvec![low[k], low[next], ring[next], ring[k]], op_id, Some("side"));
        m.add_face(smallvec![centre, low[next], low[k]], op_id, Some("bottom"));
    }
    Ok(m)
}

/// A solid flight of steps rising towards +y, centred on x.
pub fn make_stairs(width: f64, depth: f64, height: f64, steps: usize, op_id: u32) -> Result<PolyMesh, String> {
    if !(width > 0.0 && depth > 0.0 && height > 0.0) {
        return Err("stairs need positive width, depth and height".into());
    }
    let steps = steps.clamp(1, 64);
    let (run, rise) = (depth / steps as f64, height / steps as f64);
    // side silhouette in (y, z), counter-clockwise
    let mut outline = vec![(0.0, 0.0), (depth, 0.0), (depth, height)];
    for k in (1..steps).rev() {
        outline.push((run * k as f64, rise * (k + 1) as f64));
        outline.push((run * k as f64, rise * k as f64));
    }
    outline.push((0.0, rise));
    let mut m = primitives::make_extrude_2d(&outline, -width / 2.0, width / 2.0, op_id)?;
    for v in &mut m.verts {
        *v = Vec3::new(v.z, v.x - depth / 2.0, v.y); // cyclic axis swap keeps the winding
    }
    m.surfaces.clear();
    for face in &mut m.faces {
        face.surface = None;
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshInvariants;

    fn closed(m: &PolyMesh) {
        let inv = MeshInvariants::compute(m);
        assert!(inv.watertight, "not watertight");
        assert!(inv.signed_volume > 0.0, "inside out");
    }

    #[test]
    fn new_solids_are_closed_and_right_way_out() {
        closed(&make_rock(1.0, 10, 7, 0.35, 1).unwrap());
        closed(&make_terrain(20.0, 14.0, 3.0, 12, 9, 3, 1.0, 1).unwrap());
        closed(&make_stairs(2.0, 3.0, 1.5, 6, 1).unwrap());
    }

    #[test]
    fn displacement_is_repeatable_and_keeps_topology() {
        let ball = primitives::make_sphere(1.0, 16, 10, 1);
        let a = displace(&ball, 0.2, 0.7, 5, 3).unwrap();
        let b = displace(&ball, 0.2, 0.7, 5, 3).unwrap();
        assert_eq!(a.verts, b.verts);
        assert_ne!(a.verts, displace(&ball, 0.2, 0.7, 6, 3).unwrap().verts);
        closed(&a);
    }

    #[test]
    fn budget_limits_triangles() {
        let ball = primitives::make_sphere(1.0, 48, 32, 1);
        let small = budget(&ball, 200, 2).unwrap();
        assert!(small.faces.len() <= 220, "{} faces", small.faces.len());
    }

    #[test]
    fn box_uvs_cover_every_corner() {
        let m = uv_box(&primitives::make_box(2.0, 2.0, 2.0, 1), 2.0).unwrap();
        assert!(m.faces.iter().all(|f| f.uvs.len() == f.verts.len()));
    }
}
