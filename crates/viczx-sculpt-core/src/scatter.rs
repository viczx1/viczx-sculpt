//! `scatter(item, on=target, ...)`: deterministic random copies of `item` placed on a target's
//! surface, weighted by face area. Copies are returned together, not merged into the target.

use crate::instancing::Trs;
use crate::math::Vec3;
use crate::mesh::PolyMesh;

pub struct ScatterOpts<'a> {
    pub n: usize,
    pub seed: u64,
    pub align: bool,
    pub scale: (f64, f64),
    /// "up" (normals pointing up), "side" (near-horizontal normals) or "any".
    pub mask: &'a str,
}

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Rotation matrix taking the +Z axis onto the unit vector `n`, row-major.
fn rot_z_to(n: Vec3) -> [[f64; 3]; 3] {
    let (ax, ay, az) = (-n.y, n.x, 0.0); // axis = z x n
    let c = n.z;
    let s2 = ax * ax + ay * ay;
    if s2 < 1e-12 {
        return if c >= 0.0 { [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] } else { [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]] };
    }
    let k = [[0.0, -az, ay], [az, 0.0, -ax], [-ay, ax, 0.0]];
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let k2: f64 = (0..3).map(|m| k[i][m] * k[m][j]).sum();
            r[i][j] = f64::from(u8::from(i == j)) + k[i][j] + k2 / (1.0 + c);
        }
    }
    r
}

pub fn scatter(item: &PolyMesh, target: &PolyMesh, o: &ScatterOpts<'_>, op_id: u32) -> Result<PolyMesh, String> {
    if o.n == 0 {
        return Ok(PolyMesh::new());
    }
    if !(o.scale.0.is_finite() && o.scale.1.is_finite() && o.scale.0 > 0.0 && o.scale.1 >= o.scale.0) {
        return Err("scatter needs 0 < scale low <= scale high".into());
    }
    let accept = |n: Vec3| match o.mask {
        "up" => n.z > 0.5,
        "side" => n.z.abs() < 0.5,
        _ => true,
    };
    if !matches!(o.mask, "up" | "side" | "any") {
        return Err(format!("scatter mask '{}' is not known; use \"up\", \"side\" or \"any\"", o.mask));
    }
    // Triangle list (vertices, area) per face, so area weighting is exact on n-gons.
    let mut tris: Vec<([Vec3; 3], Vec3, f64)> = Vec::new();
    for fi in 0..target.faces.len() {
        let nrm = target.face_normal(fi);
        if !accept(nrm) {
            continue;
        }
        for t in target.triangulate_face(fi) {
            let v = [target.verts[t[0]], target.verts[t[1]], target.verts[t[2]]];
            let area = 0.5 * (v[1] - v[0]).cross(v[2] - v[0]).len();
            if area > 1e-12 {
                tris.push((v, nrm, area));
            }
        }
    }
    let total: f64 = tris.iter().map(|t| t.2).sum();
    if tris.is_empty() || total <= 0.0 {
        return Err(format!("scatter found no target faces matching mask \"{}\"", o.mask));
    }
    // Bounding sphere of the item about its own box centre: copies keep this sphere apart, so
    // no two copies touch and the scatter stays a valid multi-shell solid.
    let (ilo, ihi) = item.verts.iter().fold((Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN)), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let ic = (ilo + ihi) * 0.5;
    let rb = item.verts.iter().map(|&p| (p - ic).len()).fold(0.0, f64::max);
    let mut rng = Rng(o.seed ^ 0xA076_1D64_78BD_642F);
    let mut out = PolyMesh::new();
    let mut placed_spheres: Vec<(Vec3, f64)> = Vec::new();
    let mut placed = 0usize;
    let mut attempts = 0usize;
    while placed < o.n && attempts < o.n * 50 {
        attempts += 1;
        let pick = rng.unit() * total;
        let mut acc = 0.0;
        let tri = tris.iter().find(|t| {
            acc += t.2;
            acc >= pick
        });
        let Some((v, nrm, _)) = tri.or(tris.last()) else { break };
        let (mut u, mut w) = (rng.unit(), rng.unit());
        if u + w > 1.0 {
            u = 1.0 - u;
            w = 1.0 - w;
        }
        let p = v[0] + (v[1] - v[0]) * u + (v[2] - v[0]) * w;
        let s = o.scale.0 + (o.scale.1 - o.scale.0) * rng.unit();
        let r = if o.align { rot_z_to(*nrm) } else { [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
        // Random yaw about the local normal, so repeats do not look stamped.
        let yaw = rng.unit() * std::f64::consts::TAU;
        let (sn, cs) = if o.align { yaw.sin_cos() } else { (0.0, 1.0) };
        let rz = [[cs, -sn, 0.0], [sn, cs, 0.0], [0.0, 0.0, 1.0]];
        let mut l = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                let v: f64 = (0..3).map(|m| r[i][m] * rz[m][j]).sum();
                l[i][j] = v * s;
            }
        }
        // Item centre after the linear part, so the copy's bounding sphere sits on the sampled point.
        let lc = Vec3::new(
            l[0][0] * ic.x + l[0][1] * ic.y + l[0][2] * ic.z,
            l[1][0] * ic.x + l[1][1] * ic.y + l[1][2] * ic.z,
            l[2][0] * ic.x + l[2][1] * ic.y + l[2][2] * ic.z,
        );
        let centre = p;
        let radius = rb * s;
        if placed_spheres.iter().any(|&(q, rq)| (q - centre).len() < (rq + radius) * 1.02) {
            continue;
        }
        let Some(trs) = Trs::from_mat3_translation(l, centre - lc) else { continue };
        let copy = trs.transform_mesh(item);
        out.append_mesh(&copy);
        placed_spheres.push((centre, radius));
        placed += 1;
    }
    if placed == 0 {
        return Err("scatter could not place any copies".into());
    }
    let _ = op_id;
    Ok(out)
}
