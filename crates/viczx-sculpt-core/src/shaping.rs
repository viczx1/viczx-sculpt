//! General shaping tools for organic and product forms:
//! - `rings`: loft through horizontal superellipse stations (round to squarish), optional
//!   smooth interpolation between stations and dome caps.
//! - `refine` / `displace_with`: midpoint subdivision and vertex displacement along the
//!   smooth normal (or a supplied direction), used by expression displacement and ribs.
//! - `wrap`: bend flat geometry around a cylinder.
//! - `ribs`: radial grip grooves between two heights of a body of revolution.

use crate::math::Vec3;
use crate::mesh::{edge_key, PolyMesh};
use smallvec::{smallvec, SmallVec};
use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, PI};

/// Upper bound on triangles produced by refinement, to keep meshes and checks tractable.
const MAX_TRIS: usize = 400_000;

/// One station of a `rings` body: superellipse radii `rx`, `ry`, exponent `n` and centre
/// offset `(cx, cy)` at height `z`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingRow {
    pub z: f64,
    pub rx: f64,
    pub ry: f64,
    pub n: f64,
    pub cx: f64,
    pub cy: f64,
}

/// Options for [`make_rings`].
#[derive(Clone, Copy, Debug)]
pub struct RingsOpts {
    pub segs: usize,
    pub cap: bool,
    pub round_caps: bool,
    pub smooth: usize,
    pub ox: f64,
    pub oy: f64,
}

fn comp(v: Vec3, i: usize) -> f64 {
    match i {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

fn with_comp(mut v: Vec3, i: usize, val: f64) -> Vec3 {
    match i {
        0 => v.x = val,
        1 => v.y = val,
        _ => v.z = val,
    }
    v
}

fn axis_index(axis: char) -> usize {
    match axis {
        'x' | 'X' => 0,
        'y' | 'Y' => 1,
        _ => 2,
    }
}

/// Point on the superellipse `|x/rx|^n + |y/ry|^n = 1`, parametrised by angle `t`.
/// Uniform steps in `t` cluster points near the corners of squarish sections.
fn superellipse_point(t: f64, rx: f64, ry: f64, n: f64) -> (f64, f64) {
    let (s, c) = t.sin_cos();
    let ex = c.signum() * c.abs().powf(2.0 / n);
    let ey = s.signum() * s.abs().powf(2.0 / n);
    (rx * ex, ry * ey)
}

/// Uniform Catmull-Rom between `p1` and `p2`.
fn catmull_rom(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Inserts `smooth` interpolated stations between each pair of rows. Radii, exponent and
/// centre follow Catmull-Rom; heights stay linear so the stations remain strictly ordered.
pub fn expand_rows(rows: &[RingRow], smooth: usize) -> Vec<RingRow> {
    if smooth == 0 || rows.len() < 2 {
        return rows.to_vec();
    }
    let k = smooth.min(64);
    let m = rows.len();
    let mut out = Vec::with_capacity((m - 1) * (k + 1) + 1);
    for i in 0..m - 1 {
        let (a, b) = (rows[i], rows[i + 1]);
        let p0 = rows[i.saturating_sub(1)];
        let p3 = rows[(i + 2).min(m - 1)];
        out.push(a);
        for j in 1..=k {
            let t = j as f64 / (k + 1) as f64;
            let f = |g: fn(&RingRow) -> f64| catmull_rom(g(&p0), g(&a), g(&b), g(&p3), t);
            out.push(RingRow {
                z: a.z + (b.z - a.z) * t,
                rx: f(|r| r.rx).max(1e-6),
                ry: f(|r| r.ry).max(1e-6),
                n: f(|r| r.n).max(0.2),
                cx: f(|r| r.cx),
                cy: f(|r| r.cy),
            });
        }
    }
    out.push(rows[m - 1]);
    out
}

/// One topological level of a rings body while its faces are being stitched.
enum Layer {
    Ring(Vec<usize>),
    Apex(usize),
}

/// Lofts a closed (or open) body through superellipse stations. Each station is sampled at
/// `segs` angles, so corners of squarish sections get proportionally more vertices.
pub fn make_rings(rows: &[RingRow], opts: &RingsOpts, op_id: u32) -> Result<PolyMesh, String> {
    if rows.len() < 2 {
        return Err("rings needs at least 2 rows (z, rx, ry)".into());
    }
    for (i, r) in rows.iter().enumerate() {
        if ![r.z, r.rx, r.ry, r.n, r.cx, r.cy].iter().all(|v| v.is_finite()) {
            return Err(format!("rings row {i} has a non-finite value"));
        }
        if r.rx <= 1e-9 || r.ry <= 1e-9 {
            return Err(format!("rings row {i}: rx and ry must be positive (rx={}, ry={})", r.rx, r.ry));
        }
        if r.n <= 1e-9 {
            return Err(format!("rings row {i}: superellipse exponent n must be positive (n={})", r.n));
        }
        if i > 0 && r.z <= rows[i - 1].z {
            return Err(format!("rings rows must have increasing z (row {i} z={} <= {})", r.z, rows[i - 1].z));
        }
    }
    let segs = opts.segs.clamp(8, 256);
    let rows = expand_rows(rows, opts.smooth);
    let first = rows[0];
    let last = rows[rows.len() - 1];
    let mut m = PolyMesh::new();

    let ring_at = |m: &mut PolyMesh, row: &RingRow, scale: f64, dz: f64| -> Vec<usize> {
        (0..segs)
            .map(|i| {
                let t = 2.0 * PI * (i as f64) / (segs as f64);
                let (ex, ey) = superellipse_point(t, row.rx * scale, row.ry * scale, row.n);
                m.add_vert(Vec3::new(row.cx + opts.ox + ex, row.cy + opts.oy + ey, row.z + dz))
            })
            .collect()
    };

    const DOME_STEPS: usize = 6;
    let mut layers: Vec<Layer> = Vec::new();
    if opts.round_caps {
        // Dome height equals the smaller end radius; each dome ring shrinks by cos(phi) while rising by sin(phi).
        let h_bot = first.rx.min(first.ry);
        let h_top = last.rx.min(last.ry);
        let apex_b = m.add_vert(Vec3::new(first.cx + opts.ox, first.cy + opts.oy, first.z - h_bot));
        layers.push(Layer::Apex(apex_b));
        for k in (1..DOME_STEPS).rev() {
            let phi = k as f64 / DOME_STEPS as f64 * FRAC_PI_2;
            layers.push(Layer::Ring(ring_at(&mut m, &first, phi.cos(), -h_bot * phi.sin())));
        }
        for row in &rows {
            layers.push(Layer::Ring(ring_at(&mut m, row, 1.0, 0.0)));
        }
        for k in 1..DOME_STEPS {
            let phi = k as f64 / DOME_STEPS as f64 * FRAC_PI_2;
            layers.push(Layer::Ring(ring_at(&mut m, &last, phi.cos(), h_top * phi.sin())));
        }
        let apex_t = m.add_vert(Vec3::new(last.cx + opts.ox, last.cy + opts.oy, last.z + h_top));
        layers.push(Layer::Apex(apex_t));
    } else {
        for row in &rows {
            layers.push(Layer::Ring(ring_at(&mut m, row, 1.0, 0.0)));
        }
    }
    let closed = opts.round_caps || opts.cap;

    for pair in layers.windows(2) {
        match (&pair[0], &pair[1]) {
            (Layer::Ring(a), Layer::Ring(b)) => {
                for i in 0..segs {
                    let j = (i + 1) % segs;
                    m.add_face(smallvec![a[i], a[j], b[j], b[i]], op_id, Some("side"));
                }
            }
            (Layer::Apex(p), Layer::Ring(b)) => {
                for i in 0..segs {
                    let j = (i + 1) % segs;
                    m.add_face(smallvec![*p, b[j], b[i]], op_id, Some("dome"));
                }
            }
            (Layer::Ring(a), Layer::Apex(p)) => {
                for i in 0..segs {
                    let j = (i + 1) % segs;
                    m.add_face(smallvec![a[i], a[j], *p], op_id, Some("dome"));
                }
            }
            (Layer::Apex(_), Layer::Apex(_)) => {}
        }
    }
    if opts.cap && !opts.round_caps {
        if let (Some(Layer::Ring(bot)), Some(Layer::Ring(top))) = (layers.first(), layers.last()) {
            let bot_rev: SmallVec<[usize; 4]> = bot.iter().rev().copied().collect();
            m.add_face(bot_rev, op_id, Some("bottom"));
            let top_f: SmallVec<[usize; 4]> = top.iter().copied().collect();
            m.add_face(top_f, op_id, Some("top"));
        }
    }
    if closed {
        m.ensure_outward_winding();
    } else {
        m.open_surface = true;
    }
    Ok(m)
}

/// One conforming refinement pass: every edge accepted by `marked` is split at its midpoint.
/// Triangles with one marked edge are bisected (green), triangles with three are quartered
/// (red); a triangle with two marked edges also marks its third edge, so the result has no
/// T-junctions and stays watertight. Returns `None` when no edge is marked.
fn split_marked(tri: &PolyMesh, marked: &dyn Fn(Vec3, Vec3) -> bool) -> Result<Option<PolyMesh>, String> {
    let mut hot: HashSet<(usize, usize)> = HashSet::new();
    for f in &tri.faces {
        for k in 0..3 {
            let (a, b) = (f.verts[k], f.verts[(k + 1) % 3]);
            if marked(tri.verts[a], tri.verts[b]) {
                hot.insert(edge_key(a, b));
            }
        }
    }
    if hot.is_empty() {
        return Ok(None);
    }
    loop {
        let mut changed = false;
        for f in &tri.faces {
            let e = [
                edge_key(f.verts[0], f.verts[1]),
                edge_key(f.verts[1], f.verts[2]),
                edge_key(f.verts[2], f.verts[0]),
            ];
            if e.iter().filter(|k| hot.contains(k)).count() == 2 {
                for k in e {
                    changed |= hot.insert(k);
                }
            }
        }
        if !changed {
            break;
        }
    }
    if tri.faces.len() * 4 > MAX_TRIS {
        return Err(format!(
            "refinement would exceed {MAX_TRIS} triangles; lower subdiv / raise max_edge or use a coarser base mesh"
        ));
    }
    let mut out = PolyMesh::new();
    out.verts = tri.verts.clone();
    out.materials = tri.materials.clone();
    out.smooth_angle_deg = tri.smooth_angle_deg;
    out.weighted_normals = tri.weighted_normals;
    out.pivot = tri.pivot;
    out.open_surface = tri.open_surface;
    let mut mid: HashMap<(usize, usize), usize> = HashMap::with_capacity(hot.len());
    fn mid_vertex(out: &mut PolyMesh, mid: &mut HashMap<(usize, usize), usize>, a: usize, b: usize) -> usize {
        *mid.entry(edge_key(a, b)).or_insert_with(|| {
            let p = (out.verts[a] + out.verts[b]) * 0.5;
            out.add_vert(p)
        })
    }
    for f in &tri.faces {
        let v = [f.verts[0], f.verts[1], f.verts[2]];
        let marks: Vec<usize> = (0..3).filter(|&k| hot.contains(&edge_key(v[k], v[(k + 1) % 3]))).collect();
        let mut pieces: Vec<[usize; 3]> = Vec::with_capacity(4);
        match marks.len() {
            1 => {
                let k = marks[0];
                let (a, b, c) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
                let m = mid_vertex(&mut out, &mut mid, a, b);
                pieces.push([a, m, c]);
                pieces.push([m, b, c]);
            }
            3 => {
                let m01 = mid_vertex(&mut out, &mut mid, v[0], v[1]);
                let m12 = mid_vertex(&mut out, &mut mid, v[1], v[2]);
                let m20 = mid_vertex(&mut out, &mut mid, v[2], v[0]);
                pieces.extend([[v[0], m01, m20], [m01, v[1], m12], [m20, m12, v[2]], [m01, m12, m20]]);
            }
            _ => pieces.push(v),
        }
        for t in pieces {
            let nf = out.add_face(SmallVec::from_slice(&t), f.op_id, None);
            out.faces[nf].mat_id = f.mat_id;
            out.faces[nf].tags = f.tags.clone();
        }
    }
    Ok(Some(out))
}

/// Triangulates, applies `rounds` uniform splits, then keeps splitting every edge that
/// `marker` accepts (up to a fixed depth). `None` marker means uniform splits only.
pub fn refine(mesh: &PolyMesh, rounds: usize, marker: Option<&dyn Fn(Vec3, Vec3) -> bool>) -> Result<PolyMesh, String> {
    let mut cur = mesh.triangulated();
    for _ in 0..rounds {
        if let Some(next) = split_marked(&cur, &|_, _| true)? {
            cur = next;
        }
    }
    if let Some(mk) = marker {
        for depth in 0.. {
            if depth >= 24 {
                return Err("refinement depth limit reached (max_edge too small for this mesh)".into());
            }
            match split_marked(&cur, mk)? {
                Some(next) => cur = next,
                None => break,
            }
        }
    }
    Ok(cur)
}

/// Moves each vertex of a triangle mesh along `dir(p, smooth_normal)` by `height(p, unit_dir)`.
/// Rejects displacements that flip a face, since that would leave a self-folded surface.
pub fn displace_with(
    mesh: &PolyMesh,
    dir: &dyn Fn(Vec3, Vec3) -> Vec3,
    height: &dyn Fn(Vec3, Vec3) -> f64,
) -> Result<PolyMesh, String> {
    let mut normals = vec![Vec3::ZERO; mesh.verts.len()];
    for f in &mesh.faces {
        let (a, b, c) = (mesh.verts[f.verts[0]], mesh.verts[f.verts[1]], mesh.verts[f.verts[2]]);
        let n = (b - a).cross(c - a);
        for &v in &f.verts {
            normals[v] += n;
        }
    }
    let mut out = mesh.clone();
    for (v, p) in mesh.verts.iter().enumerate() {
        let nsm = normals[v].normalized();
        let d = dir(*p, nsm);
        if d.len() < 1e-12 {
            continue;
        }
        let d = d.normalized();
        let h = height(*p, d);
        if !h.is_finite() {
            return Err("displacement produced a non-finite height".into());
        }
        out.verts[v] = *p + d * h;
    }
    for f in &mesh.faces {
        let (a, b, c) = (mesh.verts[f.verts[0]], mesh.verts[f.verts[1]], mesh.verts[f.verts[2]]);
        let (a2, b2, c2) = (out.verts[f.verts[0]], out.verts[f.verts[1]], out.verts[f.verts[2]]);
        let old = (b - a).cross(c - a);
        let new = (b2 - a2).cross(c2 - a2);
        if old.len_sq() > 1e-18 && old.dot(new) < 0.0 {
            return Err(
                "displacement folds a face (height too large for this mesh resolution); lower the height or raise subdiv / lower max_edge"
                    .into(),
            );
        }
    }
    for f in &mut out.faces {
        f.surface = None;
    }
    out.surfaces.clear();
    Ok(out)
}

/// `displace(expr="height = ...")`: refines the mesh, then moves each vertex along its smooth
/// normal by the texture-expression `height` output (model units, evaluated at the vertex).
pub fn displace_expr(mesh: &PolyMesh, src: &str, subdiv: usize, max_edge: Option<f64>, seed: u64) -> Result<PolyMesh, String> {
    let prog = crate::texexpr::compile(src)?;
    if !prog.writes_height() {
        return Err("displace(expr=...) must assign height, e.g. \"height = 0.002 * noise(p * 8)\"".into());
    }
    let long = move |a: Vec3, b: Vec3| max_edge.is_some_and(|l| (a - b).len() > l);
    let fine = refine(mesh, subdiv, Some(&long))?;
    displace_with(&fine, &|_, n| n, &|p, n| prog.eval(p, n, 0.0, seed).height.unwrap_or(0.0))
}

/// Bends flat geometry (arc along x, axial along y, thickness along z) around a cylinder of
/// `radius`. Positive z moves away from the axis, so a label or embossed logo keeps its
/// front face outward. `axis` picks the cylinder direction (z, y or x).
pub fn wrap(mesh: &PolyMesh, radius: f64, axis: char) -> Result<PolyMesh, String> {
    if !radius.is_finite() || radius <= 1e-9 {
        return Err(format!("wrap needs a positive radius (got {radius})"));
    }
    let lim = radius * 0.15;
    let long = |a: Vec3, b: Vec3| (a - b).len() > lim;
    let mut out = refine(mesh, 0, Some(&long))?;
    let (mut xmin, mut xmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in &out.verts {
        xmin = xmin.min(v.x);
        xmax = xmax.max(v.x);
    }
    let circ = 2.0 * PI * radius;
    if xmax - xmin > circ * 0.98 {
        return Err(format!(
            "wrap: flat width {:.4} exceeds the circumference {:.4} of radius {radius}; use a larger radius",
            xmax - xmin,
            circ
        ));
    }
    for v in &mut out.verts {
        let (s, c) = (v.x / radius).sin_cos();
        let rho = radius + v.z;
        *v = match axis_index(axis) {
            0 => Vec3::new(v.y, rho * c, rho * s),
            1 => Vec3::new(rho * c, v.y, rho * s),
            _ => Vec3::new(rho * c, rho * s, v.y),
        };
    }
    for f in &mut out.faces {
        f.surface = None;
    }
    out.surfaces.clear();
    if !out.open_surface {
        out.ensure_outward_winding();
    }
    Ok(out)
}

/// Options for [`ribs`].
#[derive(Clone, Copy, Debug)]
pub struct RibOpts {
    pub n: usize,
    pub depth: f64,
    pub z0: Option<f64>,
    pub z1: Option<f64>,
    pub axis: char,
    pub width: f64,
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let s = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// Radial grip grooves on a body of revolution about `axis`: `n` grooves of angular width
/// `width` (fraction of the pitch), `depth` deep, fading in and out over the band `z0..z1`.
/// A negative depth raises ribs instead of cutting grooves.
pub fn ribs(mesh: &PolyMesh, o: &RibOpts) -> Result<PolyMesh, String> {
    if o.n == 0 || !o.depth.is_finite() {
        return Err("ribs needs n >= 1 and a finite depth".into());
    }
    if !(o.width > 0.0 && o.width <= 1.0) {
        return Err("ribs width must be in (0, 1]".into());
    }
    let a = axis_index(o.axis);
    let (i1, i2) = match a {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for v in &mesh.verts {
        for i in 0..3 {
            let c = comp(*v, i);
            lo = with_comp(lo, i, comp(lo, i).min(c));
            hi = with_comp(hi, i, comp(hi, i).max(c));
        }
    }
    if !lo.x.is_finite() {
        return Err("ribs needs a non-empty mesh".into());
    }
    let centre = Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, (lo.z + hi.z) * 0.5);
    let mut rmax = 0.0f64;
    for v in &mesh.verts {
        let d = with_comp(*v - centre, a, 0.0);
        rmax = rmax.max(d.len());
    }
    let z0 = o.z0.unwrap_or(comp(lo, a));
    let z1 = o.z1.unwrap_or(comp(hi, a));
    if z1.partial_cmp(&z0) != Some(std::cmp::Ordering::Greater) {
        return Err(format!("ribs needs z1 > z0 (z0={z0}, z1={z1})"));
    }
    // Six samples across each groove pitch, measured along the circumferential direction only,
    // so tall bands are not refined where the grooves do not need it.
    let pitch_target = (2.0 * PI * rmax / (o.n as f64 * 6.0)).max(1e-6) * 1.05;
    let axis_unit = with_comp(Vec3::ZERO, a, 1.0);
    // Only edges on the outer wall are refined: a cap's fan chords cross its interior, so their
    // midpoints sit well inside the outline and are skipped.
    // Edges on the end planes of the band (cap faces) are never refined, which keeps end caps
    // from cascading; a knurled cap should therefore use enough segments on its own.
    let eps = 1e-6 * (z1 - z0);
    let around = |p: Vec3, q: Vec3| -> bool {
        let mid = (p + q) * 0.5;
        if comp(mid, a) <= z0 + eps || comp(mid, a) >= z1 - eps {
            return false;
        }
        let rd = with_comp(mid - centre, a, 0.0);
        let rim = with_comp(p - centre, a, 0.0).len().max(with_comp(q - centre, a, 0.0).len());
        if rd.len() < 1e-12 || rd.len() < 0.98 * rim {
            return false;
        }
        let tangent = axis_unit.cross(rd.normalized());
        (q - p).dot(tangent).abs() > pitch_target
    };
    let fine = refine(mesh, 0, Some(&around))?;
    let half = o.width * 0.5;
    let soft = 0.3 * half;
    let fade = 0.12 * (z1 - z0);
    let n = o.n as f64;
    let c1 = comp(centre, i1);
    let c2 = comp(centre, i2);
    displace_with(
        &fine,
        &|p, _| {
            let d = with_comp(p - centre, a, 0.0);
            if d.len() < 1e-12 {
                Vec3::ZERO
            } else {
                d.normalized()
            }
        },
        &|p, _| {
            let theta = (comp(p, i2) - c2).atan2(comp(p, i1) - c1);
            let u = (n * theta / (2.0 * PI)).rem_euclid(1.0);
            let groove = 1.0 - smoothstep(half - soft, half + soft, (u - 0.5).abs());
            let t = comp(p, a);
            let ramp = smoothstep(z0, z0 + fade, t) * (1.0 - smoothstep(z1 - fade, z1, t));
            -o.depth * groove * ramp
        },
    )
}
