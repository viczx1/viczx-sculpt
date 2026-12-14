//! Convex hull (incremental quickhull) producing a closed, outward-wound triangle mesh.
//!
//! Each step takes the furthest outside point of some hull face, removes every face that
//! sees it, and stitches new faces from the horizon edges to that point. Visibility is
//! evaluated globally over alive faces, which is robust enough for the tolerance used here
//! and keeps the bookkeeping simple (O(F) per insertion).

use crate::math::Vec3;
use crate::mesh::PolyMesh;

#[derive(Clone)]
struct HullFace {
    v: [usize; 3],
    n: Vec3,
    d: f64,
    alive: bool,
    outside: Vec<usize>,
}

fn plane_of(pts: &[Vec3], v: [usize; 3]) -> (Vec3, f64) {
    let (a, b, c) = (pts[v[0]], pts[v[1]], pts[v[2]]);
    let n = (b - a).cross(c - a).normalized();
    (n, n.dot(a))
}

fn signed_dist(f: &HullFace, p: Vec3) -> f64 {
    f.n.dot(p) - f.d
}

/// Build a face whose normal points away from `interior` (a point strictly inside the hull).
fn oriented_face(pts: &[Vec3], mut v: [usize; 3], interior: Vec3) -> HullFace {
    let (mut n, mut d) = plane_of(pts, v);
    if n.dot(interior) - d > 0.0 {
        v.swap(1, 2);
        let (n2, d2) = plane_of(pts, v);
        n = n2;
        d = d2;
    }
    HullFace { v, n, d, alive: true, outside: Vec::new() }
}

/// Convex hull of `points` as a triangle mesh with outward winding.
///
/// Errors when fewer than four non-coplanar points are supplied.
pub fn convex_hull(points: &[Vec3], op_id: u32) -> Result<PolyMesh, String> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err("hull: non-finite point".into());
    }
    let mut lo = Vec3::new(f64::MAX, f64::MAX, f64::MAX);
    let mut hi = Vec3::new(f64::MIN, f64::MIN, f64::MIN);
    for p in points {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let diag = (hi - lo).len();
    if !(diag > 1e-12) {
        return Err("hull needs at least 4 non-coplanar points".into());
    }
    let eps = 1e-9 * diag;

    // Initial simplex: p0, farthest from p0, farthest from that line, farthest from that plane.
    let p0 = 0usize;
    let p1 = (0..points.len())
        .max_by(|&a, &b| (points[a] - points[p0]).len_sq().total_cmp(&(points[b] - points[p0]).len_sq()))
        .unwrap_or(p0);
    if (points[p1] - points[p0]).len() <= eps {
        return Err("hull needs at least 4 non-coplanar points".into());
    }
    let dir = (points[p1] - points[p0]).normalized();
    let line_dist = |p: Vec3| (p - points[p0]).cross(dir).len();
    let p2 = (0..points.len())
        .max_by(|&a, &b| line_dist(points[a]).total_cmp(&line_dist(points[b])))
        .unwrap_or(p0);
    if line_dist(points[p2]) <= eps {
        return Err("hull needs at least 4 non-coplanar points".into());
    }
    let (n012, d012) = plane_of(points, [p0, p1, p2]);
    let plane_dist = |p: Vec3| (n012.dot(p) - d012).abs();
    let p3 = (0..points.len())
        .max_by(|&a, &b| plane_dist(points[a]).total_cmp(&plane_dist(points[b])))
        .unwrap_or(p0);
    if plane_dist(points[p3]) <= eps {
        return Err("hull needs at least 4 non-coplanar points".into());
    }

    let simplex = [p0, p1, p2, p3];
    let interior = (points[p0] + points[p1] + points[p2] + points[p3]) * 0.25;
    let mut faces: Vec<HullFace> = vec![
        oriented_face(points, [p0, p1, p2], interior),
        oriented_face(points, [p0, p1, p3], interior),
        oriented_face(points, [p0, p2, p3], interior),
        oriented_face(points, [p1, p2, p3], interior),
    ];

    // Assign every other point to the first face it lies outside of.
    for (i, p) in points.iter().enumerate() {
        if simplex.contains(&i) {
            continue;
        }
        if let Some(f) = faces.iter_mut().find(|f| signed_dist(f, *p) > eps) {
            f.outside.push(i);
        }
    }

    loop {
        let Some(fi) = faces.iter().position(|f| f.alive && !f.outside.is_empty()) else {
            break;
        };
        // Furthest point of this face's outside set becomes the apex.
        let apex = {
            let f = &faces[fi];
            *f.outside
                .iter()
                .max_by(|&&a, &&b| signed_dist(f, points[a]).total_cmp(&signed_dist(f, points[b])))
                .unwrap()
        };
        let pa = points[apex];

        // Visible faces: every alive face that sees the apex.
        let visible: Vec<usize> = faces
            .iter()
            .enumerate()
            .filter(|(_, f)| f.alive && signed_dist(f, pa) > eps)
            .map(|(i, _)| i)
            .collect();

        // Orphaned points from visible faces get redistributed after the new faces exist.
        let mut orphans: Vec<usize> = Vec::new();
        for &vi in &visible {
            orphans.append(&mut faces[vi].outside);
            faces[vi].alive = false;
        }

        // Horizon: directed edges of visible faces whose reverse is not part of a visible face.
        let mut directed: Vec<(usize, usize)> = Vec::with_capacity(visible.len() * 3);
        for &vi in &visible {
            let v = faces[vi].v;
            directed.push((v[0], v[1]));
            directed.push((v[1], v[2]));
            directed.push((v[2], v[0]));
        }
        let horizon: Vec<(usize, usize)> = directed
            .iter()
            .filter(|(a, b)| !directed.contains(&(*b, *a)))
            .copied()
            .collect();

        let first_new = faces.len();
        for (a, b) in horizon {
            // Keep the horizon edge direction so the new face is outward as well.
            let (n, d) = plane_of(points, [a, b, apex]);
            let mut f = HullFace { v: [a, b, apex], n, d, alive: true, outside: Vec::new() };
            if f.n.dot(interior) - f.d > 0.0 {
                f.v = [a, apex, b];
                let (n2, d2) = plane_of(points, f.v);
                f.n = n2;
                f.d = d2;
            }
            faces.push(f);
        }

        for idx in orphans {
            if idx == apex {
                continue;
            }
            let p = points[idx];
            if let Some(f) = faces[first_new..].iter_mut().find(|f| signed_dist(f, p) > eps) {
                f.outside.push(idx);
            }
        }
    }

    // Emit the surviving faces with compact vertex indices.
    let mut out = PolyMesh::new();
    let mut remap = vec![usize::MAX; points.len()];
    for f in faces.iter().filter(|f| f.alive) {
        let mut ids = [0usize; 3];
        for (k, &vi) in f.v.iter().enumerate() {
            if remap[vi] == usize::MAX {
                remap[vi] = out.add_vert(points[vi]);
            }
            ids[k] = remap[vi];
        }
        out.add_face(ids.to_vec(), op_id, Some("hull"));
    }
    if out.faces.len() < 4 {
        return Err("hull needs at least 4 non-coplanar points".into());
    }
    Ok(out)
}
