//! Self-critique hints for `--critique` and MCP lint.
//!
//! These checks target the failure modes an agent ships most often: a blockout of stacked
//! primitives, parts floating in air or buried in another part, flat untextured surfaces next to
//! painted ones, a figure with no face, and specks too small to see. Every finding is
//! [`LintSeverity::Hint`], so a model that is fine produces no output and costs no tokens.
//! All checks are deterministic and read only the mesh, its analytic surface tags and the scene
//! bounds. Each finding can be silenced with `allow(<kind>, <part>)`.

use crate::analytic::AnalyticSurface;
use crate::boolean::connected_face_groups;
use crate::invariants::{LintFinding, LintSeverity};
use crate::math::Vec3;
use crate::mesh::PolyMesh;
use crate::spatial::point_inside_triangles;
use std::collections::BTreeSet;

/// One scene entry (named part or instance) as seen by the hints.
pub(crate) struct HintItem<'a> {
    pub name: &'a str,
    pub mesh: &'a PolyMesh,
    pub bmin: Vec3,
    pub bmax: Vec3,
}

/// Largest deviation (fraction of the radius) that still counts as a perfect sphere or cylinder.
const ROUND_SPREAD: f64 = 0.04;
/// A face normal whose largest component is this fraction of its length counts as axis-aligned.
const AXIS_ALIGNED: f64 = 0.999;
/// Gap (fraction of scene diagonal) below which parts count as touching.
const FLOAT_FRAC: f64 = 0.02;
/// Share of primitive surface area above which a part is a blockout candidate.
const PRIMITIVE_SHARE: f64 = 0.8;
/// Faces that must agree on one sphere centre before it counts as a sphere in the part.
const SPHERE_MIN_FACES: usize = 6;
/// Largest number of sample points used to test whether one part is buried in another.
const SINK_SAMPLES: usize = 256;

const BLOCKOUT_MSG: &str = "looks like stacked primitives: shape it with limb()/blend() (organic) or rings()/smooth_profile() (products); for animals use creature()";
const SINKING_MSG: &str = "is mostly buried in";

/// A sphere (centre, radius) supported by several faces of one part.
#[derive(Clone, Copy)]
struct SphereCluster {
    centre: Vec3,
    radius: f64,
    faces: usize,
}

/// Geometry summary of one entry, computed once per lint run.
struct PartStat {
    area: f64,
    primitive_area: f64,
    spheres: Vec<SphereCluster>,
    faces: usize,
    blend_faces: usize,
    painted: bool,
    creature: bool,
}

impl PartStat {
    fn of(mesh: &PolyMesh) -> Self {
        let mut st = Self {
            area: 0.0,
            primitive_area: 0.0,
            spheres: Vec::new(),
            faces: mesh.faces.len(),
            blend_faces: mesh.faces.iter().filter(|f| f.tags.iter().any(|t| t.as_str() == "blend")).count(),
            painted: painted(mesh),
            creature: mesh.materials.iter().any(|m| is_creature_face_material(&m.name)),
        };
        let (lo, hi) = bounds(mesh);
        let part_diag = (hi - lo).len();
        let vert_faces = vertex_faces(mesh);

        for group in &connected_face_groups(mesh) {
            let axis_count = group.iter().filter(|&&fi| axis_aligned(face_normal_area(mesh, fi).0)).count();
            // A cube has equidistant corners, so "round" is only judged on curved, non-blended shells.
            let curved = axis_count * 2 < group.len();
            let blended = group.iter().any(|&fi| mesh.faces[fi].tags.iter().any(|t| t.as_str() == "blend"));
            let (round_sphere, round_axis) = if curved && !blended { round_shell(mesh, group) } else { (None, false) };
            if let Some((c, r)) = round_sphere {
                add_sphere(&mut st.spheres, c, r, group.len());
            }
            for &fi in group {
                let (n, area) = face_normal_area(mesh, fi);
                st.area += area;
                let face = &mesh.faces[fi];
                let surf_prim = face
                    .surface
                    .as_ref()
                    .and_then(|s| mesh.surfaces.get(s.id as usize))
                    .is_some_and(|s| {
                        matches!(
                            s,
                            AnalyticSurface::Sphere { .. } | AnalyticSurface::Cylinder { .. } | AnalyticSurface::Cone { .. }
                        )
                    });
                let is_blend = face.tags.iter().any(|t| t.as_str() == "blend");
                let local = if is_blend { None } else { local_sphere(mesh, &vert_faces, fi, part_diag) };
                if let Some((c, r)) = local {
                    add_sphere(&mut st.spheres, c, r, 1);
                }
                if surf_prim || axis_aligned(n) || round_sphere.is_some() || round_axis || local.is_some() {
                    st.primitive_area += area;
                }
            }
        }
        st
    }

    fn primitive_share(&self) -> f64 {
        if self.area > 1e-18 { self.primitive_area / self.area } else { 0.0 }
    }

    /// Distinct spheres supported by enough faces (a union of spheres keeps one face cluster each).
    fn sphere_count(&self) -> usize {
        self.spheres.iter().filter(|c| c.faces >= SPHERE_MIN_FACES).count()
    }

    /// Organic when shaped with `blend()`/`limb()` (or a creature, which is blended).
    fn organic(&self) -> bool {
        self.creature || (self.faces > 0 && self.blend_faces * 2 >= self.faces)
    }
}

/// Run every self-critique hint over the scene and append the findings.
pub(crate) fn scene_hints(items: &[HintItem<'_>], intersecting: &[(usize, usize)], out: &mut Vec<LintFinding>) {
    let Some(first) = items.first() else { return };
    let (mut lo, mut hi) = (first.bmin, first.bmax);
    for it in items {
        lo = lo.min(it.bmin);
        hi = hi.max(it.bmax);
    }
    let diag = (hi - lo).len();
    if diag.is_nan() || diag <= 1e-12 {
        return;
    }
    let stats: Vec<PartStat> = items.iter().map(|it| PartStat::of(it.mesh)).collect();
    let mut push = |code: &str, part: &str, message: String| {
        out.push(LintFinding {
            severity: LintSeverity::Hint,
            code: code.into(),
            part: part.into(),
            message,
        });
    };

    // BLOCKOUT: mostly raw primitives, several of them spheres (per part, or across the scene).
    for (it, st) in items.iter().zip(&stats) {
        if !it.mesh.open_surface && !st.painted && st.primitive_share() >= PRIMITIVE_SHARE && st.sphere_count() >= 3 {
            push("BLOCKOUT", it.name, BLOCKOUT_MSG.into());
        }
    }
    let sphere_parts = stats
        .iter()
        .filter(|s| !s.painted && s.sphere_count() >= 1 && s.primitive_share() >= PRIMITIVE_SHARE)
        .count();
    if items.len() >= 3 && sphere_parts >= 3 && sphere_parts * 2 >= items.len() && !stats.iter().any(|s| s.organic()) {
        push("BLOCKOUT", "scene", format!("{BLOCKOUT_MSG} ({sphere_parts} of {} parts are bare spheres)", items.len()));
    }

    // UNTEXTURED: a large plain part next to painted or organic parts.
    let total_area: f64 = stats.iter().map(|s| s.area).sum();
    let rich_scene = stats.iter().any(|s| s.painted || s.organic());
    if items.len() >= 2 && rich_scene && total_area > 1e-18 {
        for (it, st) in items.iter().zip(&stats) {
            if !st.painted && !st.creature && st.area >= 0.15 * total_area {
                push(
                    "UNTEXTURED",
                    it.name,
                    "flat default colour next to painted or organic parts: paint(...) or material(...)".into(),
                );
            }
        }
    }

    // FLOATING: off the ground and not touching any other part.
    let tol = FLOAT_FRAC * diag;
    if items.len() >= 2 {
        for (i, it) in items.iter().enumerate() {
            if it.mesh.open_surface || is_airborne_name(it.name) || it.bmin.z <= tol {
                continue;
            }
            let nearest = items
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, o)| (gap(it, o), o.name))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((g, other)) = nearest {
                if g > tol {
                    push("FLOATING", it.name, format!("floats {g:.3} above {other}: use on({other}) or align_z0()"));
                }
            }
        }
    }

    // SINKING: a part more than half inside another part.
    for &(ia, ib) in intersecting {
        let (a, b) = (&items[ia], &items[ib]);
        if inside_fraction(a.mesh, b) > 0.5 {
            push("SINKING", a.name, format!("{SINKING_MSG} {}", b.name));
        }
        if inside_fraction(b.mesh, a) > 0.5 {
            push("SINKING", b.name, format!("{SINKING_MSG} {}", a.name));
        }
    }

    // FACELESS: a tall blended figure with no detail on its upper front.
    for (i, (it, st)) in items.iter().zip(&stats).enumerate() {
        if it.mesh.open_surface || st.creature || st.faces == 0 || st.blend_faces * 2 < st.faces {
            continue;
        }
        let size = it.bmax - it.bmin;
        if size.z <= 1.05 * size.x.max(size.y) {
            continue;
        }
        let y_front = it.bmin.y + 0.35 * size.y;
        let z_top = it.bmin.z + 0.55 * size.z;
        let mut mats = BTreeSet::new();
        for (fi, c) in face_centroids(it.mesh) {
            if c.y <= y_front && c.z >= z_top {
                mats.insert(it.mesh.faces[fi].mat_id);
            }
        }
        if mats.len() >= 2 {
            continue;
        }
        let attached = items.iter().enumerate().any(|(j, o)| {
            j != i
                && o.bmin.x <= it.bmax.x
                && o.bmax.x >= it.bmin.x
                && o.bmin.y <= y_front
                && o.bmax.y >= it.bmin.y
                && o.bmin.z <= it.bmax.z
                && o.bmax.z >= z_top
        });
        if !attached {
            push("FACELESS", it.name, "has no face: add eyes and a nose with stick()".into());
        }
    }

    // TINY: a speck that will not show in a render.
    if items.len() >= 2 {
        for it in items {
            if (it.bmax - it.bmin).len() < 0.002 * diag {
                push("TINY", it.name, "is too small to see at this scale: scale it up or remove it".into());
            }
        }
    }
}

fn is_creature_face_material(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["eye", "pupil", "nose", "glint"].iter().any(|k| n.contains(k))
}

fn is_airborne_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["sky", "cloud", "bird", "lamp"].iter().any(|k| n.contains(k))
}

/// True when the part carries a paint, texture, vertex colour or a non-default material.
fn painted(mesh: &PolyMesh) -> bool {
    mesh.materials.len() > 1
        || mesh.materials.first().is_some_and(|m| m.name != "default" || m.texture.is_some())
        || mesh.faces.iter().any(|f| f.mat_id != 0 || !f.colors.is_empty())
}

fn bounds(mesh: &PolyMesh) -> (Vec3, Vec3) {
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &mesh.verts {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    if lo.x > hi.x { (Vec3::ZERO, Vec3::ZERO) } else { (lo, hi) }
}

/// Unnormalised face normal (fan of cross products) and the face area.
fn face_normal_area(mesh: &PolyMesh, fi: usize) -> (Vec3, f64) {
    let vs = &mesh.faces[fi].verts;
    if vs.len() < 3 {
        return (Vec3::ZERO, 0.0);
    }
    let p0 = mesh.verts[vs[0]];
    let mut n = Vec3::ZERO;
    for i in 1..vs.len() - 1 {
        n += (mesh.verts[vs[i]] - p0).cross(mesh.verts[vs[i + 1]] - p0);
    }
    (n, 0.5 * n.len())
}

fn axis_aligned(n: Vec3) -> bool {
    let l = n.len();
    l > 1e-18 && n.x.abs().max(n.y.abs()).max(n.z.abs()) / l > AXIS_ALIGNED
}

fn vertex_faces(mesh: &PolyMesh) -> Vec<Vec<usize>> {
    let mut vf = vec![Vec::new(); mesh.verts.len()];
    for (fi, f) in mesh.faces.iter().enumerate() {
        for &v in &f.verts {
            vf[v].push(fi);
        }
    }
    vf
}

/// Sphere whose surface the whole shell follows (vertices at equal distance from the bbox centre),
/// and whether the shell is a cylinder or cone around one coordinate axis (radius linear in height).
fn round_shell(mesh: &PolyMesh, group: &[usize]) -> (Option<(Vec3, f64)>, bool) {
    let verts: BTreeSet<usize> = group.iter().flat_map(|&fi| mesh.faces[fi].verts.iter().copied()).collect();
    if verts.len() < 6 {
        return (None, false);
    }
    let pts: Vec<Vec3> = verts.iter().map(|&v| mesh.verts[v]).collect();
    let (lo, hi) = pts.iter().fold(
        (Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY), Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let c = (lo + hi) * 0.5;
    // a sphere has vertices on many latitudes; a cylinder's two rims are equidistant from the
    // centre by accident, so each axis must show several distinct levels
    let tol = 1e-6 * (hi - lo).len().max(1e-12);
    let layered = (0..3).all(|k| distinct_levels(pts.iter().map(|p| component(*p, k)).collect(), tol) >= 4);
    let radii: Vec<f64> = pts.iter().map(|p| (*p - c).len()).collect();
    let sphere = if layered { round_radii(&radii).map(|r| (c, r)) } else { None };
    let axis = (0..3).any(|k| {
        let t: Vec<f64> = pts.iter().map(|p| component(*p - c, k)).collect();
        let r: Vec<f64> = pts.iter().map(|p| radial_from_axis(*p - c, k)).collect();
        linear_radius_fits(&t, &r)
    });
    (sphere, axis)
}

/// Number of distinct values, merging values closer than `tol`.
fn distinct_levels(mut vals: Vec<f64>, tol: f64) -> usize {
    vals.sort_by(f64::total_cmp);
    let mut count = 0;
    let mut last = f64::NEG_INFINITY;
    for v in vals {
        if v - last > tol {
            count += 1;
            last = v;
        }
    }
    count
}

fn component(v: Vec3, k: usize) -> f64 {
    match k {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// Distance of `v` from the coordinate axis `k` through the origin.
fn radial_from_axis(v: Vec3, k: usize) -> f64 {
    match k {
        0 => Vec3::new(0.0, v.y, v.z).len(),
        1 => Vec3::new(v.x, 0.0, v.z).len(),
        _ => Vec3::new(v.x, v.y, 0.0).len(),
    }
}

/// Mean radius when every radius deviates from it by at most [`ROUND_SPREAD`].
fn round_radii(radii: &[f64]) -> Option<f64> {
    if radii.is_empty() {
        return None;
    }
    let mean = radii.iter().sum::<f64>() / radii.len() as f64;
    let ok = mean > 1e-9 && radii.iter().all(|r| (r - mean).abs() <= ROUND_SPREAD * mean);
    ok.then_some(mean)
}

/// Least-squares line `r = a + b t`: true when it fits every point within [`ROUND_SPREAD`] of the
/// largest radius, and `t` actually varies (a cylinder has `b = 0`, a cone has `b != 0`).
fn linear_radius_fits(t: &[f64], r: &[f64]) -> bool {
    let n = t.len() as f64;
    let rmax = r.iter().copied().fold(0.0_f64, f64::max);
    if t.len() < 3 || rmax <= 1e-9 {
        return false;
    }
    let st: f64 = t.iter().sum();
    let sr: f64 = r.iter().sum();
    let stt: f64 = t.iter().map(|x| x * x).sum();
    let str_: f64 = t.iter().zip(r).map(|(x, y)| x * y).sum();
    let den = n * stt - st * st;
    if den <= 1e-18 {
        return false;
    }
    let b = (n * str_ - st * sr) / den;
    let a = (sr - b * st) / n;
    t.iter().zip(r).all(|(x, y)| (y - (a + b * x)).abs() <= ROUND_SPREAD * rmax)
}

/// Local sphere through a face and its one-ring of neighbouring vertices: a least-squares fit whose
/// residual is within [`ROUND_SPREAD`] and whose face normals point along the radius.
fn local_sphere(mesh: &PolyMesh, vert_faces: &[Vec<usize>], fi: usize, max_radius: f64) -> Option<(Vec3, f64)> {
    let mut ids: BTreeSet<usize> = BTreeSet::new();
    for &v in &mesh.faces[fi].verts {
        for &g in &vert_faces[v] {
            ids.extend(mesh.faces[g].verts.iter().copied());
        }
    }
    if ids.len() < 6 {
        return None;
    }
    let pts: Vec<Vec3> = ids.iter().map(|&v| mesh.verts[v]).collect();
    // |p|^2 = 2 c.p + d  with d = r^2 - |c|^2, solved through its 4x4 normal equations
    let mut m = [[0.0_f64; 4]; 4];
    let mut rhs = [0.0_f64; 4];
    for p in &pts {
        let row = [2.0 * p.x, 2.0 * p.y, 2.0 * p.z, 1.0];
        let b = p.dot(*p);
        for i in 0..4 {
            for j in 0..4 {
                m[i][j] += row[i] * row[j];
            }
            rhs[i] += row[i] * b;
        }
    }
    let sol = solve4(m, rhs)?;
    let c = Vec3::new(sol[0], sol[1], sol[2]);
    let r2 = sol[3] + c.dot(c);
    if r2.is_nan() || r2 <= 1e-18 {
        return None;
    }
    let r = r2.sqrt();
    if r > max_radius || pts.iter().any(|p| ((*p - c).len() - r).abs() > ROUND_SPREAD * r) {
        return None;
    }
    let (n, _) = face_normal_area(mesh, fi);
    let dir = face_centroid(mesh, fi) - c;
    let (nl, dl) = (n.len(), dir.len());
    if nl < 1e-18 || dl < 1e-18 || (n.dot(dir) / (nl * dl)).abs() < 0.95 {
        return None;
    }
    umbilic(mesh, vert_faces, fi, r).then_some((c, r))
}

/// A sphere bends the same way in every tangent direction: each neighbouring face's normal turns
/// towards its centroid's offset at rate `1/r`. A cylinder or cone stays straight along its axis
/// (normal change zero), so it fails here even when its vertices fit a sphere to the tolerance.
fn umbilic(mesh: &PolyMesh, vert_faces: &[Vec<usize>], fi: usize, r: f64) -> bool {
    let Some(nf) = unit(face_normal_area(mesh, fi).0) else { return false };
    let pf = face_centroid(mesh, fi);
    let target = 1.0 / r;
    let mut seen = BTreeSet::new();
    let (mut pass, mut fail) = (0usize, 0usize);
    for &v in &mesh.faces[fi].verts {
        for &g in &vert_faces[v] {
            if g == fi || !seen.insert(g) {
                continue;
            }
            let Some(mut ng) = unit(face_normal_area(mesh, g).0) else { return false };
            if ng.dot(nf) < 0.0 {
                ng = -ng;
            }
            let t0 = face_centroid(mesh, g) - pf;
            let t = t0 - nf * t0.dot(nf);
            let tl = t.len();
            // a near-coincident neighbour gives a noisy rate; skip it
            if tl < 0.02 * r {
                continue;
            }
            let ds = ng - nf;
            let dsl = ds.len();
            let cos = ds.dot(t) / (dsl * tl).max(1e-300);
            let kappa = dsl / tl;
            if cos >= 0.9 && kappa >= 0.65 * target && kappa <= 1.35 * target {
                pass += 1;
            } else {
                fail += 1;
            }
        }
    }
    // union seams leave a few skinny triangles; a cylinder fails on every axial neighbour
    pass >= 3 && fail * 5 <= pass + fail
}

fn unit(v: Vec3) -> Option<Vec3> {
    let l = v.len();
    (l > 1e-18).then(|| v * (1.0 / l))
}

/// Gaussian elimination with partial pivoting; `None` for a singular (for example planar) system.
fn solve4(mut m: [[f64; 4]; 4], mut rhs: [f64; 4]) -> Option<[f64; 4]> {
    let scale = m.iter().flatten().fold(0.0_f64, |a, &x| a.max(x.abs()));
    if scale.is_nan() || scale <= 0.0 {
        return None;
    }
    for col in 0..4 {
        let piv = (col..4).max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))?;
        if m[piv][col].abs() <= 1e-12 * scale {
            return None;
        }
        m.swap(col, piv);
        rhs.swap(col, piv);
        for row in col + 1..4 {
            let f = m[row][col] / m[col][col];
            let pivot = m[col];
            for (k, cell) in m[row].iter_mut().enumerate().skip(col) {
                *cell -= f * pivot[k];
            }
            rhs[row] -= f * rhs[col];
        }
    }
    let mut x = [0.0_f64; 4];
    for row in (0..4).rev() {
        let s: f64 = (row + 1..4).map(|k| m[row][k] * x[k]).sum();
        x[row] = (rhs[row] - s) / m[row][row];
    }
    Some(x)
}

/// Record a sphere, merging it into an existing cluster when the centres agree.
fn add_sphere(spheres: &mut Vec<SphereCluster>, centre: Vec3, radius: f64, faces: usize) {
    if let Some(s) = spheres.iter_mut().find(|s| (s.centre - centre).len() <= 0.25 * s.radius.min(radius)) {
        s.faces += faces;
        return;
    }
    spheres.push(SphereCluster { centre, radius, faces });
}

/// Bounding-box distance between two entries (zero when they overlap).
fn gap(a: &HintItem<'_>, b: &HintItem<'_>) -> f64 {
    let axis = |a0: f64, a1: f64, b0: f64, b1: f64| (b0 - a1).max(a0 - b1).max(0.0);
    let dx = axis(a.bmin.x, a.bmax.x, b.bmin.x, b.bmax.x);
    let dy = axis(a.bmin.y, a.bmax.y, b.bmin.y, b.bmax.y);
    let dz = axis(a.bmin.z, a.bmax.z, b.bmin.z, b.bmax.z);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn face_centroid(mesh: &PolyMesh, fi: usize) -> Vec3 {
    let vs = &mesh.faces[fi].verts;
    let sum = vs.iter().fold(Vec3::ZERO, |acc, &v| acc + mesh.verts[v]);
    sum * (1.0 / vs.len().max(1) as f64)
}

/// Face indices with their centroids, stride-limited to [`SINK_SAMPLES`].
fn face_centroids(mesh: &PolyMesh) -> Vec<(usize, Vec3)> {
    let stride = mesh.faces.len().div_ceil(SINK_SAMPLES).max(1);
    (0..mesh.faces.len()).step_by(stride).map(|fi| (fi, face_centroid(mesh, fi))).collect()
}

/// Fraction of (sampled) face centroids of `inner` that lie inside `outer`'s volume.
fn inside_fraction(inner: &PolyMesh, outer: &HintItem<'_>) -> f64 {
    let samples = face_centroids(inner);
    if samples.is_empty() {
        return 0.0;
    }
    let total = samples.len();
    let hit = samples
        .iter()
        .filter(|(_, p)| {
            p.x >= outer.bmin.x
                && p.x <= outer.bmax.x
                && p.y >= outer.bmin.y
                && p.y <= outer.bmax.y
                && p.z >= outer.bmin.z
                && p.z <= outer.bmax.z
                && point_inside_triangles(triangles(outer.mesh), *p)
        })
        .count();
    hit as f64 / total as f64
}

fn triangles(mesh: &PolyMesh) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    mesh.faces.iter().flat_map(move |f| {
        let vs = &f.verts;
        (1..vs.len().saturating_sub(1)).map(move |i| [mesh.verts[vs[0]], mesh.verts[vs[i]], mesh.verts[vs[i + 1]]])
    })
}
