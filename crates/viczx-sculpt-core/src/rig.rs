//! Basic rigging: bones, automatic linear-blend skin weights, posing and rotation keyframes.
//!
//! Conventions: model space is Z-up. Euler angles are XYZ in degrees (rotation about X first,
//! then Y, then Z, i.e. `R = Rz * Ry * Rx`) and are applied about the bone head, in the bone's
//! parent frame. Rest pose has identity rotations, so a child bone's rest translation is
//! `head - parent_head`.

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use serde::{Deserialize, Serialize};

/// Maximum number of bone influences stored per vertex (glTF `JOINTS_0`/`WEIGHTS_0` VEC4).
pub const MAX_INFLUENCES: usize = 4;

/// `(name, head, tail, parent_name_or_empty)` as written in `rig([...])`.
pub type BoneSpec = (String, [f64; 3], [f64; 3], String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    pub head: [f64; 3],
    pub tail: [f64; 3],
    pub parent: Option<usize>,
}

/// A rotation keyframe: euler XYZ degrees for `bone` at `time` seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RotKey {
    pub time: f64,
    pub bone: usize,
    pub rot_deg: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub name: String,
    pub fps: f64,
    pub keys: Vec<RotKey>,
}

/// Skeleton attached to a [`PolyMesh`]. `skin` holds one entry per mesh vertex (joint indices
/// and normalised weights); it is only valid while the vertex count is unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
    pub skin: Vec<([u16; 4], [f32; 4])>,
    pub animations: Vec<Animation>,
}

type M4 = [[f64; 4]; 4];
const ID4: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

/// Validate bone specs (unique names, known parents, no cycles, non-zero length).
pub fn build_bones(specs: &[BoneSpec]) -> Result<Vec<Bone>, String> {
    if specs.is_empty() {
        return Err("rig: need at least one bone".into());
    }
    for (i, (name, _, _, _)) in specs.iter().enumerate() {
        if name.trim().is_empty() {
            return Err("rig: bone names must not be empty".into());
        }
        if specs[..i].iter().any(|s| &s.0 == name) {
            return Err(format!("rig: duplicate bone '{name}'"));
        }
    }
    let mut bones = Vec::with_capacity(specs.len());
    for (name, head, tail, parent) in specs {
        if dist2(*head, *tail) < 1e-18 {
            return Err(format!("rig: bone '{name}' has zero length"));
        }
        let parent_idx = if parent.is_empty() {
            None
        } else {
            Some(
                specs
                    .iter()
                    .position(|s| &s.0 == parent)
                    .ok_or_else(|| format!("rig: bone '{name}' has unknown parent '{parent}'"))?,
            )
        };
        bones.push(Bone { name: name.clone(), head: *head, tail: *tail, parent: parent_idx });
    }
    let n = bones.len();
    for i in 0..n {
        let mut cur = Some(i);
        let mut steps = 0usize;
        while let Some(c) = cur {
            steps += 1;
            if steps > n {
                return Err(format!("rig: parent cycle involving bone '{}'", bones[i].name));
            }
            cur = bones[c].parent;
        }
    }
    Ok(bones)
}

fn seg_dist2(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if len2 > 1e-300 {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist2(p, [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t])
}

/// Automatic skin weights: inverse-square distance to each bone segment, keep the largest
/// `MAX_INFLUENCES`, normalise to sum 1.
pub fn compute_skin(mesh: &PolyMesh, bones: &[Bone]) -> Vec<([u16; 4], [f32; 4])> {
    mesh.verts
        .iter()
        .map(|v| {
            let p = [v.x, v.y, v.z];
            let mut cand: Vec<(f64, usize)> = bones
                .iter()
                .enumerate()
                .map(|(i, b)| (1.0 / seg_dist2(p, b.head, b.tail).max(1e-12), i))
                .collect();
            cand.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            cand.truncate(MAX_INFLUENCES);
            let sum: f64 = cand.iter().map(|c| c.0).sum();
            let mut joints = [0u16; 4];
            let mut weights = [0f32; 4];
            for (k, (w, i)) in cand.iter().enumerate() {
                joints[k] = *i as u16;
                weights[k] = (w / sum) as f32;
            }
            (joints, weights)
        })
        .collect()
}

/// Rig `mesh` with the given bones and automatic skin weights (replaces any existing rig).
pub fn rig_mesh(mesh: &mut PolyMesh, specs: &[BoneSpec]) -> Result<(), String> {
    let bones = build_bones(specs)?;
    if mesh.verts.is_empty() {
        return Err("rig: mesh has no vertices".into());
    }
    refine_for_bending(mesh, &bones);
    let skin = compute_skin(mesh, &bones);
    mesh.skeleton = Some(Box::new(Skeleton { bones, skin, animations: Vec::new() }));
    Ok(())
}

/// A mesh needs vertex rows along its bones to bend at the joints (a plain cylinder has only its two
/// caps): slice it along the bones' main direction when it has fewer than about 6 rows per bone.
fn refine_for_bending(mesh: &mut PolyMesh, bones: &[Bone]) {
    let mut span = [0.0f64; 3];
    for b in bones {
        for (k, s) in span.iter_mut().enumerate() {
            *s += (b.tail[k] - b.head[k]).abs();
        }
    }
    let axis = if span[0] >= span[1] && span[0] >= span[2] {
        0
    } else if span[1] >= span[2] {
        1
    } else {
        2
    };
    let want = (bones.len() * 6).clamp(8, 48);
    let mut rows: Vec<i64> = mesh.verts.iter().map(|v| ([v.x, v.y, v.z][axis] * 1e6).round() as i64).collect();
    rows.sort_unstable();
    rows.dedup();
    if rows.len() >= want {
        return;
    }
    let (lo, hi) = mesh.verts.iter().fold((f64::MAX, f64::MIN), |(l, h), v| {
        let t = [v.x, v.y, v.z][axis];
        (l.min(t), h.max(t))
    });
    for i in 1..want {
        slice_at(mesh, axis, lo + (hi - lo) * i as f64 / want as f64);
    }
}

/// Split every face that crosses the plane `coordinate[axis] == t`, sharing the new edge points
/// between neighbouring faces so the mesh stays closed. Per-corner UVs and colours are interpolated.
fn slice_at(mesh: &mut PolyMesh, axis: usize, t: f64) {
    use std::collections::HashMap;
    let coord = |p: Vec3| [p.x, p.y, p.z][axis];
    let eps = 1e-9 * (1.0 + t.abs());
    let mut cut_points: HashMap<(usize, usize), usize> = HashMap::new();
    let faces = std::mem::take(&mut mesh.faces);
    for face in faces {
        let n = face.verts.len();
        let side: Vec<f64> = face.verts.iter().map(|&v| coord(mesh.verts[v]) - t).collect();
        let crosses = side.iter().any(|&d| d < -eps) && side.iter().any(|&d| d > eps);
        if !crosses {
            mesh.faces.push(face);
            continue;
        }
        // walk the loop, inserting a point on every edge whose ends lie on opposite sides
        let (has_uv, has_col) = (face.uvs.len() == n, face.colors.len() == n);
        let mut verts = Vec::new();
        let mut uvs = Vec::new();
        let mut cols = Vec::new();
        let mut on_plane = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b) = (face.verts[i], face.verts[j]);
            verts.push(a);
            on_plane.push(side[i].abs() <= eps);
            if has_uv {
                uvs.push(face.uvs[i]);
            }
            if has_col {
                cols.push(face.colors[i]);
            }
            if (side[i] < -eps && side[j] > eps) || (side[i] > eps && side[j] < -eps) {
                let w = side[i] / (side[i] - side[j]);
                let key = if a < b { (a, b) } else { (b, a) };
                let p = mesh.verts[a] + (mesh.verts[b] - mesh.verts[a]) * w;
                let vi = *cut_points.entry(key).or_insert_with(|| {
                    mesh.verts.push(p);
                    mesh.verts.len() - 1
                });
                verts.push(vi);
                on_plane.push(true);
                let lerp = |x: f32, y: f32| x + (y - x) * w as f32;
                if has_uv {
                    uvs.push([lerp(face.uvs[i][0], face.uvs[j][0]), lerp(face.uvs[i][1], face.uvs[j][1])]);
                }
                if has_col {
                    let (c0, c1) = (face.colors[i], face.colors[j]);
                    cols.push([lerp(c0[0], c1[0]), lerp(c0[1], c1[1]), lerp(c0[2], c1[2]), lerp(c0[3], c1[3])]);
                }
            }
        }
        // a convex face meets the plane at exactly two points: split it there into two faces
        let cuts: Vec<usize> = (0..verts.len()).filter(|&k| on_plane[k]).collect();
        let make = |idx: Vec<usize>| {
            let mut f = face.clone();
            f.verts = idx.iter().map(|&k| verts[k]).collect();
            f.uvs = if has_uv { idx.iter().map(|&k| uvs[k]).collect() } else { Vec::new() };
            f.colors = if has_col { idx.iter().map(|&k| cols[k]).collect() } else { Vec::new() };
            f
        };
        if cuts.len() == 2 && cuts[1] - cuts[0] >= 2 && verts.len() - (cuts[1] - cuts[0]) >= 2 {
            let (c0, c1) = (cuts[0], cuts[1]);
            mesh.faces.push(make((c0..=c1).collect()));
            mesh.faces.push(make((c1..verts.len()).chain(0..=c0).collect()));
        } else {
            // unusual shape: keep it as one face with the new points on its edges (still closed)
            mesh.faces.push(make((0..verts.len()).collect()));
        }
    }
}

/// Index of the bone called `name` on a rigged mesh.
pub fn bone_index(mesh: &PolyMesh, name: &str) -> Result<usize, String> {
    let skel = mesh.skeleton.as_deref().ok_or("rig: mesh has no skeleton (use | rig(...) first)")?;
    skel.bones
        .iter()
        .position(|b| b.name == name)
        .ok_or_else(|| format!("rig: unknown bone '{name}'"))
}

/// Add (or replace, by name) a rotation animation on a rigged mesh.
pub fn add_animation(mesh: &mut PolyMesh, name: &str, fps: f64, keys: Vec<RotKey>) -> Result<(), String> {
    let skel = mesh.skeleton.as_mut().ok_or("anim: mesh has no skeleton (use | rig(...) first)")?;
    if name.trim().is_empty() {
        return Err("anim: animation name must not be empty".into());
    }
    if !(fps.is_finite() && fps > 0.0) {
        return Err("anim: fps must be positive".into());
    }
    if keys.is_empty() {
        return Err(format!("anim '{name}': no keyframes"));
    }
    for k in &keys {
        if k.bone >= skel.bones.len() {
            return Err(format!("anim '{name}': bone index {} out of range", k.bone));
        }
        if !(k.time.is_finite() && k.time >= 0.0) {
            return Err(format!("anim '{name}': keyframe times must be >= 0"));
        }
        if k.rot_deg.iter().any(|r| !r.is_finite()) {
            return Err(format!("anim '{name}': non-finite rotation"));
        }
    }
    let anim = Animation { name: name.to_string(), fps, keys };
    match skel.animations.iter_mut().find(|a| a.name == name) {
        Some(existing) => *existing = anim,
        None => skel.animations.push(anim),
    }
    Ok(())
}

fn quat_axis(axis: [f64; 3], deg: f64) -> [f64; 4] {
    let h = deg.to_radians() * 0.5;
    let s = h.sin();
    [axis[0] * s, axis[1] * s, axis[2] * s, h.cos()]
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// Quaternion `(x, y, z, w)` for XYZ euler degrees, `R = Rz * Ry * Rx`.
pub fn euler_quat(e: [f64; 3]) -> [f64; 4] {
    let qx = quat_axis([1.0, 0.0, 0.0], e[0]);
    let qy = quat_axis([0.0, 1.0, 0.0], e[1]);
    let qz = quat_axis([0.0, 0.0, 1.0], e[2]);
    quat_mul(qz, quat_mul(qy, qx))
}

fn mat_mul(a: &M4, b: &M4) -> M4 {
    let mut r = [[0.0; 4]; 4];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}

fn translate_m(t: [f64; 3]) -> M4 {
    let mut m = ID4;
    m[0][3] = t[0];
    m[1][3] = t[1];
    m[2][3] = t[2];
    m
}

fn rot_m(q: [f64; 4]) -> M4 {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y), 0.0],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x), 0.0],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn mul_point(m: &M4, p: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    ]
}

/// Rest translation of a bone relative to its parent joint (or the origin for roots).
pub(crate) fn rest_offset(bones: &[Bone], i: usize) -> [f64; 3] {
    let h = bones[i].head;
    match bones[i].parent {
        None => h,
        Some(p) => {
            let ph = bones[p].head;
            [h[0] - ph[0], h[1] - ph[1], h[2] - ph[2]]
        }
    }
}

/// Skinning matrices `S_j = W_j * T(-head_j)` in model space, given per-bone rotation quaternions.
pub(crate) fn skin_matrices(bones: &[Bone], quats: &[[f64; 4]]) -> Vec<M4> {
    let n = bones.len();
    let mut world: Vec<Option<M4>> = vec![None; n];
    let mut progress = true;
    while progress {
        progress = false;
        for i in 0..n {
            if world[i].is_some() {
                continue;
            }
            let parent_world = match bones[i].parent {
                None => Some(ID4),
                Some(p) => world[p],
            };
            if let Some(pw) = parent_world {
                let local = mat_mul(&translate_m(rest_offset(bones, i)), &rot_m(quats[i]));
                world[i] = Some(mat_mul(&pw, &local));
                progress = true;
            }
        }
    }
    (0..n)
        .map(|i| {
            let h = bones[i].head;
            mat_mul(&world[i].unwrap_or(ID4), &translate_m([-h[0], -h[1], -h[2]]))
        })
        .collect()
}

/// Bake a pose into the mesh vertices with linear-blend skinning. `poses` are `(bone, euler_deg)`;
/// bones not listed stay at rest. Applies to the current vertices, so pose from the rest state.
pub fn apply_pose(mesh: &mut PolyMesh, poses: &[(usize, [f64; 3])]) -> Result<(), String> {
    let skel = mesh.skeleton.as_deref().ok_or("pose: mesh has no skeleton (use | rig(...) first)")?;
    if skel.skin.len() != mesh.verts.len() {
        return Err("pose: skin weights are out of date with the mesh vertices".into());
    }
    let mut quats = vec![[0.0, 0.0, 0.0, 1.0]; skel.bones.len()];
    for &(b, e) in poses {
        if b >= skel.bones.len() {
            return Err(format!("pose: bone index {b} out of range"));
        }
        quats[b] = euler_quat(e);
    }
    let mats = skin_matrices(&skel.bones, &quats);
    let mut out = Vec::with_capacity(mesh.verts.len());
    for (vi, v) in mesh.verts.iter().enumerate() {
        let (joints, weights) = skel.skin[vi];
        let p = [v.x, v.y, v.z];
        let mut acc = [0.0f64; 3];
        for k in 0..MAX_INFLUENCES {
            let w = weights[k] as f64;
            if w == 0.0 {
                continue;
            }
            let q = mul_point(&mats[joints[k] as usize], p);
            for c in 0..3 {
                acc[c] += w * q[c];
            }
        }
        out.push(crate::math::Vec3::new(acc[0], acc[1], acc[2]));
    }
    mesh.verts = out;
    Ok(())
}

/// Map a model-space point to glTF space (Y-up when `yup`).
pub(crate) fn conv_point(p: [f64; 3], yup: bool) -> [f64; 3] {
    if yup { [p[0], p[2], -p[1]] } else { p }
}

/// Map a model-space rotation quaternion `(x, y, z, w)` to glTF space.
pub(crate) fn conv_quat(q: [f64; 4], yup: bool) -> [f64; 4] {
    if yup { [q[0], q[2], -q[1], q[3]] } else { q }
}

/// Rest translation of bone `i` in glTF units (scaled by `k`).
pub(crate) fn gltf_rest_translation(bones: &[Bone], i: usize, k: f64, yup: bool) -> [f64; 3] {
    let r = rest_offset(bones, i);
    conv_point([r[0] * k, r[1] * k, r[2] * k], yup)
}

/// Column-major MAT4 inverse bind matrices, one per bone (rest pose has no rotation).
pub(crate) fn inverse_bind_floats(bones: &[Bone], k: f64, yup: bool) -> Vec<f32> {
    let mut out = Vec::with_capacity(bones.len() * 16);
    for b in bones {
        let h = conv_point([b.head[0] * k, b.head[1] * k, b.head[2] * k], yup);
        let t = [-h[0] as f32, -h[1] as f32, -h[2] as f32];
        out.extend_from_slice(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        out.extend_from_slice(&t);
        out.push(1.0);
    }
    out
}

/// Keyframes of one animation grouped per bone as `(time, glTF-space quaternion)`, sorted by
/// time with duplicate times collapsed (the last key wins).
/// Per animated bone: its index and `(time, quaternion)` keys.
pub(crate) type Track = (usize, Vec<(f32, [f32; 4])>);

pub(crate) fn animation_tracks(anim: &Animation, bone_count: usize, yup: bool) -> Vec<Track> {
    let mut tracks: Vec<Vec<(f64, [f64; 4])>> = vec![Vec::new(); bone_count];
    for k in &anim.keys {
        let q = conv_quat(euler_quat(k.rot_deg), yup);
        tracks[k.bone].push((k.time, q));
    }
    let mut out = Vec::new();
    for (bi, mut keys) in tracks.into_iter().enumerate() {
        if keys.is_empty() {
            continue;
        }
        keys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut dedup: Vec<(f32, [f32; 4])> = Vec::new();
        for (t, q) in keys {
            let entry = (t as f32, [q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32]);
            match dedup.last_mut() {
                Some(last) if last.0 == entry.0 => *last = entry,
                _ => dedup.push(entry),
            }
        }
        out.push((bi, dedup));
    }
    out
}

/// Append `bytes` to the GLB binary chunk (4-byte aligned) as a bufferView plus an accessor
/// described by `acc` (its `bufferView` is filled in). Returns the accessor index.
pub(crate) fn push_accessor(
    bin: &mut Vec<u8>,
    bviews: &mut Vec<serde_json::Value>,
    accessors: &mut Vec<serde_json::Value>,
    bytes: &[u8],
    mut acc: serde_json::Value,
) -> usize {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let off = bin.len();
    bin.extend_from_slice(bytes);
    let bv = bviews.len();
    bviews.push(serde_json::json!({"buffer": 0, "byteOffset": off, "byteLength": bytes.len()}));
    let idx = accessors.len();
    acc["bufferView"] = serde_json::json!(bv);
    accessors.push(acc);
    idx
}
