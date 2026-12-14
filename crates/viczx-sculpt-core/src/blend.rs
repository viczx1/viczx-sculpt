//! Organic modelling added by viczx-sculpt: distance-field blending of closed meshes and tapered
//! "limb" chains into one smooth watertight skin (the job Blender does with metaballs, the skin
//! modifier and voxel remesh).

use crate::math::Vec3;
use crate::mesh::{Material, PolyMesh};
use smallvec::smallvec;

/// What goes into a blend.
pub enum Shape<'a> {
    /// A closed mesh.
    Mesh(&'a PolyMesh),
    /// A chain of rounded cones through `(point, radius)` pairs.
    Limb(&'a [(Vec3, f64)]),
}

struct Grid {
    origin: Vec3,
    h: f64,
    n: [usize; 3],
}

impl Grid {
    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.n[1] + y) * self.n[0] + x
    }
    fn len(&self) -> usize {
        self.n[0] * self.n[1] * self.n[2]
    }
    fn point(&self, x: usize, y: usize, z: usize) -> Vec3 {
        self.origin + Vec3::new(x as f64, y as f64, z as f64) * self.h
    }
    /// Grid index range covering `lo..hi` on one axis.
    fn range(&self, lo: f64, hi: f64, axis: usize) -> std::ops::Range<usize> {
        let o = [self.origin.x, self.origin.y, self.origin.z][axis];
        let n = self.n[axis] as isize;
        let a = (((lo - o) / self.h).floor() as isize).clamp(0, n);
        let b = (((hi - o) / self.h).ceil() as isize + 1).clamp(0, n);
        a as usize..b as usize
    }
}

fn triangle_distance_sq(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.len_sq();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.len_sq();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (p - (a + ab * (d1 / (d1 - d3)))).len_sq();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.len_sq();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (p - (a + ac * (d2 / (d2 - d6)))).len_sq();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return (p - (b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))))).len_sq();
    }
    let denom = 1.0 / (va + vb + vc);
    (p - (a + ab * (vb * denom) + ac * (vc * denom))).len_sq()
}

/// Signed distance to a closed mesh, exact within `band` of the surface and clamped beyond it.
fn mesh_field(mesh: &PolyMesh, g: &Grid, band: f64) -> Vec<f64> {
    let mut d2 = vec![band * band; g.len()];
    // distances are measured directly next to each triangle and carried outwards afterwards
    let seed = band.min(1.8 * g.h);
    let mut tris: Vec<[Vec3; 3]> = Vec::new();
    let mut nearest = vec![u32::MAX; g.len()];
    // x-scanline crossings per (y, z), nudged so rays never graze an exact edge or vertex
    let (ey, ez) = (g.h * 1.137e-6, g.h * 2.713e-6);
    let mut hits: Vec<Vec<(f64, i32)>> = vec![Vec::new(); g.n[1] * g.n[2]];
    for fi in 0..mesh.faces.len() {
        for [ia, ib, ic] in mesh.triangulate_face(fi) {
            let (a, b, c) = (mesh.verts[ia], mesh.verts[ib], mesh.verts[ic]);
            let ti = tris.len() as u32;
            tris.push([a, b, c]);
            let lo = Vec3::new(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y), a.z.min(b.z).min(c.z));
            let hi = Vec3::new(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y), a.z.max(b.z).max(c.z));
            for z in g.range(lo.z - seed, hi.z + seed, 2) {
                for y in g.range(lo.y - seed, hi.y + seed, 1) {
                    for x in g.range(lo.x - seed, hi.x + seed, 0) {
                        let i = g.idx(x, y, z);
                        let d = triangle_distance_sq(g.point(x, y, z), a, b, c);
                        if d < d2[i] {
                            d2[i] = d;
                            nearest[i] = ti;
                        }
                    }
                }
            }
            let det = (b.y - a.y) * (c.z - a.z) - (b.z - a.z) * (c.y - a.y);
            if det.abs() < 1e-18 {
                continue;
            }
            for z in g.range(lo.z, hi.z, 2) {
                for y in g.range(lo.y, hi.y, 1) {
                    let p = g.point(0, y, z);
                    let (py, pz) = (p.y + ey - a.y, p.z + ez - a.z);
                    let u = (py * (c.z - a.z) - pz * (c.y - a.y)) / det;
                    let v = (pz * (b.y - a.y) - py * (b.z - a.z)) / det;
                    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                        let x = a.x + u * (b.x - a.x) + v * (c.x - a.x);
                        hits[z * g.n[1] + y].push((x, if det < 0.0 { 1 } else { -1 }));
                    }
                }
            }
        }
    }
    spread(g, &tris, &mut d2, &mut nearest);
    let mut out: Vec<f64> = d2.into_iter().map(f64::sqrt).collect();
    for z in 0..g.n[2] {
        for y in 0..g.n[1] {
            let row = &mut hits[z * g.n[1] + y];
            row.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for k in 0..row.len().saturating_sub(1) {
                winding += row[k].1;
                if winding != 0 {
                    let (x0, x1) = (row[k].0, row[k + 1].0);
                    for x in g.range(x0, x1, 0) {
                        let px = g.point(x, y, z).x;
                        if px > x0 && px < x1 {
                            let i = g.idx(x, y, z);
                            out[i] = -out[i].abs();
                        }
                    }
                }
            }
        }
    }
    out
}

/// Hand each cell's nearest triangle on to its neighbours, ring by ring, while it is within reach.
fn spread(g: &Grid, tris: &[[Vec3; 3]], d2: &mut [f64], nearest: &mut [u32]) {
    let [nx, ny, nz] = g.n;
    let mut front: Vec<usize> = (0..g.len()).filter(|&i| nearest[i] != u32::MAX).collect();
    let mut queued = vec![false; g.len()];
    while !front.is_empty() {
        let mut next = Vec::new();
        for &i in &front {
            queued[i] = false;
        }
        for &i in &front {
            let (x, y, z) = (i % nx, (i / nx) % ny, i / (nx * ny));
            let t = nearest[i];
            let [a, b, c] = tris[t as usize];
            let around = [
                (x > 0).then(|| (x - 1, y, z)),
                (x + 1 < nx).then(|| (x + 1, y, z)),
                (y > 0).then(|| (x, y - 1, z)),
                (y + 1 < ny).then(|| (x, y + 1, z)),
                (z > 0).then(|| (x, y, z - 1)),
                (z + 1 < nz).then(|| (x, y, z + 1)),
            ];
            for (px, py, pz) in around.into_iter().flatten() {
                let j = g.idx(px, py, pz);
                if nearest[j] == t {
                    continue;
                }
                let d = triangle_distance_sq(g.point(px, py, pz), a, b, c);
                if d < d2[j] {
                    d2[j] = d;
                    nearest[j] = t;
                    if !queued[j] {
                        queued[j] = true;
                        next.push(j);
                    }
                }
            }
        }
        front = next;
    }
}

/// Distance to a tapered capsule: the radius varies linearly from `ra` at `a` to `rb` at `b`.
fn capsule(p: Vec3, a: Vec3, b: Vec3, ra: f64, rb: f64) -> f64 {
    let ab = b - a;
    let t = if ab.len_sq() < 1e-18 { 0.0 } else { ((p - a).dot(ab) / ab.len_sq()).clamp(0.0, 1.0) };
    (p - (a + ab * t)).len() - (ra + (rb - ra) * t)
}

fn limb_field(chain: &[(Vec3, f64)], g: &Grid, band: f64) -> Vec<f64> {
    let mut out = vec![band; g.len()];
    let single = [chain[0], chain[0]];
    let segments: Vec<&[(Vec3, f64)]> = if chain.len() < 2 { vec![&single[..]] } else { chain.windows(2).collect() };
    for s in segments {
        let ((a, ra), (b, rb)) = (s[0], s[1]);
        let pad = ra.max(rb) + band;
        for z in g.range(a.z.min(b.z) - pad, a.z.max(b.z) + pad, 2) {
            for y in g.range(a.y.min(b.y) - pad, a.y.max(b.y) + pad, 1) {
                for x in g.range(a.x.min(b.x) - pad, a.x.max(b.x) + pad, 0) {
                    let i = g.idx(x, y, z);
                    out[i] = out[i].min(capsule(g.point(x, y, z), a, b, ra, rb));
                }
            }
        }
    }
    out
}

fn smooth_min(a: f64, b: f64, k: f64) -> f64 {
    if k <= 1e-12 {
        return a.min(b);
    }
    let h = ((k - (a - b).abs()) / k).max(0.0);
    a.min(b) - h * h * k * 0.25
}

/// Fuse `add` shapes into one skin and carve `cut` shapes out of it. `k` is the radius of the
/// fillet where shapes meet (0 = hard crease), `res` the number of cells along the longest side.
pub fn blend(add: &[Shape<'_>], cut: &[Shape<'_>], k: f64, res: usize, op_id: u32) -> Result<PolyMesh, String> {
    if add.is_empty() {
        return Err("blend needs at least one shape".into());
    }
    if !k.is_finite() || k < 0.0 {
        return Err("blend needs k of zero or more".into());
    }
    let mut lo = Vec3::new(f64::MAX, f64::MAX, f64::MAX);
    let mut hi = Vec3::new(f64::MIN, f64::MIN, f64::MIN);
    let mut grow = |p: Vec3, r: f64| {
        lo = Vec3::new(lo.x.min(p.x - r), lo.y.min(p.y - r), lo.z.min(p.z - r));
        hi = Vec3::new(hi.x.max(p.x + r), hi.y.max(p.y + r), hi.z.max(p.z + r));
    };
    for s in add {
        match s {
            Shape::Mesh(m) => m.verts.iter().for_each(|&v| grow(v, 0.0)),
            Shape::Limb(c) => c.iter().for_each(|&(p, r)| grow(p, r)),
        }
    }
    for s in add.iter().chain(cut) {
        let ok = match s {
            Shape::Mesh(m) => !m.faces.is_empty() && crate::MeshInvariants::compute(m).watertight,
            Shape::Limb(c) => !c.is_empty() && c.iter().all(|&(_, r)| r.is_finite() && r > 0.0),
        };
        if !ok {
            return Err("blend needs closed (watertight) meshes and limbs with positive radii".into());
        }
    }
    let extent = hi - lo;
    let longest = extent.x.max(extent.y).max(extent.z);
    if !(longest.is_finite() && longest > 1e-9) {
        return Err("blend: the shapes have no size".into());
    }
    let h = longest / res.clamp(16, 220) as f64;
    let pad = k * 0.5 + 3.0 * h;
    let cells = |e: f64| ((e + 2.0 * pad) / h).ceil() as usize + 2;
    let g = Grid {
        // irrational-ish offset keeps samples off axis-aligned input faces
        origin: lo - Vec3::new(pad + h * 0.3137, pad + h * 0.3331, pad + h * 0.2903),
        h,
        n: [cells(extent.x), cells(extent.y), cells(extent.z)],
    };
    let band = k + 3.0 * h;
    let sample = |s: &Shape<'_>| match s {
        Shape::Mesh(m) => mesh_field(m, &g, band),
        Shape::Limb(c) => limb_field(c, &g, band),
    };

    let mut field = vec![f64::MAX; g.len()];
    let mut near = vec![f64::MAX; g.len()];
    let mut owner = vec![0u16; g.len()];
    for (si, s) in add.iter().enumerate() {
        for (i, d) in sample(s).into_iter().enumerate() {
            field[i] = if field[i] == f64::MAX { d } else { smooth_min(field[i], d, k) };
            if d < near[i] {
                near[i] = d;
                owner[i] = si as u16;
            }
        }
    }
    for s in cut {
        for (i, d) in sample(s).into_iter().enumerate() {
            field[i] = -smooth_min(-field[i], d, k);
        }
    }

    // each source keeps its own material where its surface survives
    let mut materials: Vec<Material> = Vec::new();
    let source_material: Vec<Vec<u16>> = add
        .iter()
        .map(|s| {
            let own: &[Material] = match s {
                Shape::Mesh(m) => &m.materials,
                Shape::Limb(_) => &[],
            };
            let list = if own.is_empty() { vec![Material::default()] } else { own.to_vec() };
            list.into_iter()
                .map(|m| {
                    materials.iter().position(|x| *x == m).unwrap_or_else(|| {
                        materials.push(m);
                        materials.len() - 1
                    }) as u16
                })
                .collect()
        })
        .collect();

    let mut mesh = surface_nets(&g, &field, &owner, &source_material, op_id)?;
    if materials.len() > 1 || materials.first() != Some(&Material::default()) {
        mesh.materials = materials;
    }
    mesh.smooth_angle_deg = Some(60.0);
    mesh.weighted_normals = true;
    Ok(mesh)
}

fn surface_nets(
    g: &Grid,
    field: &[f64],
    owner: &[u16],
    source_material: &[Vec<u16>],
    op_id: u32,
) -> Result<PolyMesh, String> {
    let [nx, ny, nz] = g.n;
    let mut inside: Vec<bool> = field.iter().map(|&d| d < 0.0).collect();
    crate::remesh::repair_manifold(&mut inside, nx, ny, nz);

    let mut out = PolyMesh::new();
    let mut cell_vert = vec![usize::MAX; g.len()];
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let corner = |c: usize| g.idx(x + (c & 1), y + ((c >> 1) & 1), z + ((c >> 2) & 1));
                let (mut sum, mut count) = (Vec3::ZERO, 0usize);
                for a in 0..8usize {
                    for bit in [1usize, 2, 4] {
                        if a & bit != 0 {
                            continue;
                        }
                        let b = a | bit;
                        let (ia, ib) = (corner(a), corner(b));
                        if inside[ia] == inside[ib] {
                            continue;
                        }
                        let pa = g.point(x + (a & 1), y + ((a >> 1) & 1), z + ((a >> 2) & 1));
                        let pb = g.point(x + (b & 1), y + ((b >> 1) & 1), z + ((b >> 2) & 1));
                        let (da, db) = (field[ia], field[ib]);
                        let t = if (da - db).abs() < 1e-15 { 0.5 } else { (da / (da - db)).clamp(0.02, 0.98) };
                        sum += pa + (pb - pa) * t;
                        count += 1;
                    }
                }
                if count > 0 {
                    cell_vert[g.idx(x, y, z)] = out.add_vert(sum / count as f64);
                }
            }
        }
    }

    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = g.idx(x, y, z);
                let s0 = inside[here];
                // the four cells around each grid edge leaving (x, y, z), counter-clockwise seen from +axis
                let quads = [
                    ([x + 1, y, z], [(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)]),
                    ([x, y + 1, z], [(x - 1, y, z - 1), (x - 1, y, z), (x, y, z), (x, y, z - 1)]),
                    ([x, y, z + 1], [(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)]),
                ];
                for ([ex, ey, ez], cells) in quads {
                    if ex >= nx || ey >= ny || ez >= nz {
                        continue;
                    }
                    let there = g.idx(ex, ey, ez);
                    if s0 == inside[there] {
                        continue;
                    }
                    let v = cells.map(|(cx, cy, cz)| cell_vert[g.idx(cx, cy, cz)]);
                    if v.contains(&usize::MAX) {
                        continue;
                    }
                    let q = if s0 { smallvec![v[0], v[1], v[2], v[3]] } else { smallvec![v[0], v[3], v[2], v[1]] };
                    let id = out.add_face(q, op_id, Some("blend"));
                    let src = owner[if s0 { here } else { there }] as usize;
                    out.faces[id].mat_id = source_material[src][0];
                }
            }
        }
    }
    if out.faces.is_empty() {
        return Err("blend produced no surface: raise res (the shapes are thinner than one cell)".into());
    }
    out.ensure_outward_winding();
    Ok(out)
}
