//! Procedural animals for `creature(...)`: sitting cats, kittens, dogs and puppies.
//!
//! The body is a set of proportioned sphere and limb chains that [`blend`] melts into one smooth
//! skin. Sharp parts (ears, whiskers) and the face (eyes, pupils, glints, nose, mouth) are added
//! afterwards as separate materials, so the eyes keep their own colours. The coat is a 3D texture
//! expression, so colour follows the body rather than a UV layout. Coordinates are written
//! forward = +y (in metres for size 1) and converted to the engine's Z-up, face-to-(-Y) frame.

use std::collections::HashMap;
use std::f64::consts::TAU;

use smallvec::SmallVec;

use crate::blend::{blend, Shape};
use crate::boolean::{boolean_op, BoolOp};
use crate::math::Vec3;
use crate::mesh::{Material, PolyMesh};
use crate::primitives::make_sphere;
use crate::ps2::budget;
use crate::rig::{rig_mesh, BoneSpec};
use crate::spatial::stick_to_mesh;
use crate::texture::preset;

/// Species accepted by [`creature`].
pub const SPECIES: &[&str] = &["cat", "kitten", "dog", "puppy"];
/// Poses accepted by [`creature`].
pub const POSES: &[&str] = &["sitting", "standing"];
const CAT_COATS: &[&str] = &["orange_tabby", "grey_tabby", "black", "white", "tuxedo", "calico", "siamese"];
const DOG_COATS: &[&str] = &["golden", "black", "brown", "dalmatian", "husky"];

/// Arguments of one `creature(...)` call.
pub struct CreatureSpec<'a> {
    pub species: &'a str,
    pub pose: &'a str,
    pub size: f64,
    pub coat: Option<&'a str>,
    /// Overrides for the coat colours: main, light (belly, muzzle, paws), dark (stripes, points).
    pub colors: Vec<[f32; 3]>,
    pub seed: u64,
    /// Triangle budget for the skin (body, head and legs together).
    pub tris: Option<usize>,
    pub rig: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Species {
    Cat,
    Kitten,
    Dog,
    Puppy,
}

impl Species {
    fn parse(name: &str) -> Result<Self, String> {
        Ok(match name {
            "cat" => Self::Cat,
            "kitten" => Self::Kitten,
            "dog" => Self::Dog,
            "puppy" => Self::Puppy,
            other => return Err(format!("creature: unknown species '{other}'; valid: {}", SPECIES.join(", "))),
        })
    }
    fn name(self) -> &'static str {
        match self {
            Self::Cat => "cat",
            Self::Kitten => "kitten",
            Self::Dog => "dog",
            Self::Puppy => "puppy",
        }
    }
    fn is_dog(self) -> bool {
        matches!(self, Self::Dog | Self::Puppy)
    }
    fn is_young(self) -> bool {
        matches!(self, Self::Kitten | Self::Puppy)
    }
    /// Overall scale on top of `size`.
    fn scale(self) -> f64 {
        if self.is_young() { 0.7 } else { 1.0 }
    }
    fn head_k(self) -> f64 {
        if self.is_young() { 1.22 } else { 1.0 }
    }
    fn leg_k(self) -> f64 {
        if self.is_young() { 0.8 } else { 1.0 }
    }
    fn default_tris(self) -> usize {
        // body and head about 2,300 (cat) or 3,000 (dog) triangles, plus about 160 (cat) or 220 (dog) per leg
        if self.is_dog() { 3440 } else { 2620 }
    }
    fn coats(self) -> &'static [&'static str] {
        if self.is_dog() { DOG_COATS } else { CAT_COATS }
    }
    fn default_coat(self) -> &'static str {
        if self.is_dog() { "golden" } else { "orange_tabby" }
    }
}

/// Anatomy in forward-is-+y metres at scale 1. Each entry is a point (x, forward, z) plus a radius,
/// or a centre with ellipsoid radii.
struct Layout {
    /// Spine and neck chain, rear to head.
    body: Vec<(Vec3, f64)>,
    /// Squashed spheres for the haunches: (centre, radii).
    haunches: Vec<(Vec3, Vec3)>,
    /// Front leg chains, from the shoulder down to the ground.
    legs: Vec<Vec<(Vec3, f64)>>,
    /// Paws: (centre, radii).
    paws: Vec<(Vec3, Vec3)>,
    /// Skull: (centre, radii).
    skull: (Vec3, Vec3),
    /// Cat cheek ovals: (centre, radii).
    cheeks: Vec<(Vec3, Vec3)>,
    /// Dog muzzle chain, from the skull to the nose.
    muzzle: Vec<(Vec3, f64)>,
    /// Dog floppy ear chains.
    floppy_ears: Vec<Vec<(Vec3, f64)>>,
    /// Cat ears: (base, tip, base radius).
    ears: Vec<(Vec3, Vec3, f64)>,
    /// Tail chain, from the rump round the haunch.
    tail: Vec<(Vec3, f64)>,
    /// Eyes: (centre, radius).
    eyes: Vec<(Vec3, f64)>,
    /// Nose: (centre, radius). Placed just inside the muzzle; stuck out onto the surface.
    nose: (Vec3, f64),
}

impl Layout {
    fn scale_by(&mut self, k: f64) {
        for (p, r) in &mut self.body {
            *p = *p * k;
            *r *= k;
        }
        for (c, r) in &mut self.haunches {
            *c = *c * k;
            *r = *r * k;
        }
        for chain in &mut self.legs {
            for (p, r) in chain.iter_mut() {
                *p = *p * k;
                *r *= k;
            }
        }
        for (c, r) in &mut self.paws {
            *c = *c * k;
            *r = *r * k;
        }
        for (p, r) in &mut self.tail {
            *p = *p * k;
            *r *= k;
        }
    }
}

fn cat_layout(head_k: f64, leg_k: f64) -> Layout {
    let v = Vec3::new;
    let skull = v(0.0, 0.05, 0.355);
    let mut l = Layout {
        body: vec![
            (v(0.0, -0.035, 0.085), 0.092),
            (v(0.0, -0.012, 0.15), 0.084),
            (v(0.0, 0.028, 0.22), 0.068),
            (v(0.0, 0.045, 0.28), 0.046),
        ],
        haunches: Vec::new(),
        legs: Vec::new(),
        paws: Vec::new(),
        skull: (skull, v(0.074 * head_k, 0.062 * head_k, 0.063 * head_k)),
        cheeks: Vec::new(),
        muzzle: Vec::new(),
        floppy_ears: Vec::new(),
        ears: Vec::new(),
        tail: vec![
            (v(0.0, -0.11, 0.03), 0.016),
            (v(0.04, -0.15, 0.02), 0.014),
            (v(0.08, -0.16, 0.05), 0.013),
            (v(0.1, -0.13, 0.1), 0.012),
            (v(0.09, -0.1, 0.14), 0.011),
        ],
        eyes: Vec::new(),
        nose: (v(0.0, 0.10, 0.343), 0.0085),
    };
    for sx in [-1.0, 1.0] {
        let mid_z = 0.021 + (0.065 - 0.021) * leg_k;
        let top_z = 0.021 + (0.13 - 0.021) * leg_k;
        l.legs.push(vec![
            (v(0.05 * sx, 0.05, top_z), 0.029 * leg_k),
            (v(0.052 * sx, 0.055, mid_z), 0.025 * leg_k),
            (v(0.055 * sx, 0.06, 0.021), 0.021 * leg_k),
        ]);
        l.paws.push((v(0.055 * sx, 0.085, 0.02), v(0.03, 0.04, 0.02)));
        l.haunches.push((v(0.06 * sx, -0.03, 0.075), v(0.046, 0.08, 0.064)));
        l.cheeks.push((v(0.022 * sx, 0.098, 0.333), v(0.028, 0.022, 0.022)));
        l.ears.push((skull + v(0.042 * sx, -0.006, 0.038), skull + v(0.068 * sx, -0.012, 0.11), 0.033));
        l.eyes.push((v(0.029 * sx, 0.105, 0.363), 0.0165));
    }
    l
}

fn dog_layout(head_k: f64, leg_k: f64) -> Layout {
    let mut l = cat_layout(1.0, leg_k);
    l.scale_by(1.5);
    dog_head(&mut l, Vec3::new(0.0, 0.09, 0.47), head_k);
    l
}

/// Standing cat: the body is horizontal at shoulder height with four straight legs under the
/// shoulders (front) and hips (hind), the head held up on a short neck and the tail out behind.
fn cat_standing(head_k: f64, leg_k: f64) -> Layout {
    let v = Vec3::new;
    let mut l = cat_layout(head_k, leg_k);
    let old_skull = l.skull.0;
    let new_skull = v(0.0, 0.14, 0.33);
    let delta = new_skull - old_skull;
    l.body = vec![
        (v(0.0, -0.17, 0.2), 0.085),
        (v(0.0, -0.08, 0.205), 0.09),
        (v(0.0, 0.02, 0.21), 0.084),
        (v(0.0, 0.11, 0.27), 0.05),
    ];
    // face parts keep their layout relative to the skull; they move with it
    l.skull.0 = new_skull;
    for c in &mut l.cheeks {
        c.0 += delta;
    }
    for (base, tip, _) in &mut l.ears {
        *base += delta;
        *tip += delta;
    }
    for e in &mut l.eyes {
        e.0 += delta;
    }
    l.nose.0 += delta;
    let mid = |leg_k: f64| 0.021 + (0.10 - 0.021) * leg_k;
    let top = 0.021 + (0.19 - 0.021) * leg_k;
    l.legs.clear();
    l.haunches.clear();
    l.paws.clear();
    for sx in [-1.0, 1.0] {
        l.legs.push(vec![
            (v(0.05 * sx, 0.07, top), 0.029 * leg_k),
            (v(0.052 * sx, 0.072, mid(leg_k)), 0.025 * leg_k),
            (v(0.055 * sx, 0.075, 0.021), 0.021 * leg_k),
        ]);
        l.paws.push((v(0.055 * sx, 0.085, 0.02), v(0.03, 0.04, 0.02)));
    }
    for sx in [-1.0, 1.0] {
        l.legs.push(vec![
            (v(0.06 * sx, -0.15, 0.17), 0.03 * leg_k),
            (v(0.062 * sx, -0.155, mid(leg_k)), 0.025 * leg_k),
            (v(0.06 * sx, -0.16, 0.021), 0.021 * leg_k),
        ]);
        l.paws.push((v(0.06 * sx, -0.165, 0.02), v(0.03, 0.04, 0.02)));
        l.haunches.push((v(0.06 * sx, -0.15, 0.17), v(0.05, 0.08, 0.07)));
    }
    l.tail = vec![
        (v(0.0, -0.2, 0.2), 0.016),
        (v(0.0, -0.27, 0.21), 0.014),
        (v(0.0, -0.33, 0.24), 0.013),
        (v(0.0, -0.36, 0.29), 0.012),
        (v(0.0, -0.37, 0.35), 0.011),
    ];
    l
}

/// Standing dog: the cat standing body scaled up by 1.5 with the dog head.
fn dog_standing(head_k: f64, leg_k: f64) -> Layout {
    let mut l = cat_standing(1.0, leg_k);
    l.scale_by(1.5);
    dog_head(&mut l, Vec3::new(0.0, 0.21, 0.5), head_k);
    l
}

/// Dog head, muzzle, floppy ears and eyes around `skull`, replacing the cat face parts.
fn dog_head(l: &mut Layout, skull: Vec3, head_k: f64) {
    let v = Vec3::new;
    let tip = v(0.0, skull.y + 0.158, skull.z - 0.035);
    l.skull = (skull, v(0.114 * head_k, 0.11 * head_k, 0.104 * head_k));
    l.cheeks.clear();
    l.ears.clear();
    l.muzzle = vec![(v(0.0, skull.y + 0.055, skull.z - 0.035), 0.064 * head_k), (tip, 0.046 * head_k)];
    l.floppy_ears.clear();
    l.eyes.clear();
    for sx in [-1.0, 1.0] {
        l.floppy_ears.push(vec![
            (skull + v(0.085 * sx, -0.01, 0.03), 0.028),
            (skull + v(0.11 * sx, -0.02, -0.06), 0.042),
            (skull + v(0.10 * sx, -0.02, -0.16), 0.02),
        ]);
        l.eyes.push((v(0.047 * sx, skull.y + 0.102, skull.z + 0.03), 0.02));
    }
    l.nose = (tip, 0.033);
}

/// Convert forward-is-+y anatomy into the engine frame at scale `s` (forward becomes -Y).
fn world(p: Vec3, s: f64) -> Vec3 {
    Vec3::new(p.x * s, -p.y * s, p.z * s)
}

fn centroid(m: &PolyMesh) -> Vec3 {
    let n = m.verts.len().max(1) as f64;
    m.verts.iter().fold(Vec3::ZERO, |acc, &p| acc + p) * (1.0 / n)
}

/// Give every face of `m` one material and smooth shading.
fn tint(mut m: PolyMesh, mat: &Material) -> PolyMesh {
    m.materials = vec![mat.clone()];
    for f in &mut m.faces {
        f.mat_id = 0;
    }
    m.smooth_angle_deg = Some(60.0);
    m.weighted_normals = true;
    m
}

fn material(name: String, rgb: [f32; 3], roughness: f32) -> Material {
    Material { name, color: [rgb[0], rgb[1], rgb[2], 1.0], roughness, ..Default::default() }
}

/// A closed frustum with an elliptical section, from `a` (radius `ra`) to `b` (radius `rb`). The
/// section is `flat` times as thick across the direction perpendicular to the axis and the
/// local "y" direction, so an ear is a thin plate.
fn ellipse_frustum(a: Vec3, b: Vec3, ra: f64, rb: f64, flat: f64, segs: usize, op_id: u32) -> PolyMesh {
    let axis = (b - a).normalized();
    let mut u = axis.cross(Vec3::new(0.0, 1.0, 0.0));
    if u.len_sq() < 1e-12 {
        u = axis.cross(Vec3::new(1.0, 0.0, 0.0));
    }
    let u = u.normalized(); // thin direction
    let v = axis.cross(u).normalized(); // wide direction
    let mut m = PolyMesh::new();
    let mut ring_a = Vec::with_capacity(segs);
    let mut ring_b = Vec::with_capacity(segs);
    for i in 0..segs {
        let t = TAU * i as f64 / segs as f64;
        let (sn, cs) = t.sin_cos();
        ring_a.push(m.add_vert(a + u * (cs * ra * flat) + v * (sn * ra)));
        ring_b.push(m.add_vert(b + u * (cs * rb * flat) + v * (sn * rb)));
    }
    for i in 0..segs {
        let j = (i + 1) % segs;
        m.add_face(SmallVec::<[usize; 4]>::from_slice(&[ring_a[i], ring_a[j], ring_b[j], ring_b[i]]), op_id, None);
    }
    let base: Vec<usize> = ring_a.iter().rev().copied().collect();
    m.add_face(SmallVec::<[usize; 4]>::from_vec(base), op_id, None);
    m.add_face(SmallVec::<[usize; 4]>::from_vec(ring_b), op_id, None);
    m.ensure_outward_winding();
    m
}

/// Sphere of radius `r` centred at `c`.
fn ball_mesh(c: Vec3, r: f64, op_id: u32) -> PolyMesh {
    let mut m = make_sphere(r, 14, 10, op_id);
    m.translate(c);
    m
}

/// Ellipsoid with radii `r` (after `s` scaling) centred at `c`, built from a unit UV sphere.
fn ellipsoid_mesh(c: Vec3, r: Vec3, op_id: u32) -> PolyMesh {
    let mut m = make_sphere(1.0, 16, 10, op_id);
    m.scale(r);
    m.translate(c);
    m
}

/// Scalar mask expressions for the coat: 1 inside a ball and 0 outside, in engine coordinates.
fn dist_expr(c: Vec3) -> String {
    format!(
        "sqrt((x-({:.4}))*(x-({:.4}))+(y-({:.4}))*(y-({:.4}))+(z-({:.4}))*(z-({:.4})))",
        c.x, c.x, c.y, c.y, c.z, c.z
    )
}

fn ball_mask(c: Vec3, r0: f64, r1: f64) -> String {
    format!("(1-smoothstep({r0:.4},{r1:.4},{}))", dist_expr(c))
}

fn rgb_expr(c: [f32; 3]) -> String {
    format!("rgb({:.4},{:.4},{:.4})", c[0], c[1], c[2])
}

/// Coat defaults as (main, light, dark) colours.
fn coat_palette(coat: &str) -> ([f32; 3], [f32; 3], [f32; 3]) {
    match coat {
        "orange_tabby" => ([0.90, 0.52, 0.22], [0.98, 0.86, 0.66], [0.50, 0.25, 0.10]),
        "grey_tabby" => ([0.52, 0.53, 0.56], [0.86, 0.86, 0.87], [0.22, 0.22, 0.25]),
        "black" | "tuxedo" => ([0.07, 0.07, 0.08], [0.97, 0.97, 0.95], [0.03, 0.03, 0.03]),
        "white" => ([0.95, 0.94, 0.91], [0.90, 0.88, 0.84], [0.85, 0.80, 0.80]),
        "calico" => ([0.97, 0.95, 0.92], [0.90, 0.48, 0.16], [0.08, 0.07, 0.07]),
        "siamese" => ([0.93, 0.88, 0.76], [0.94, 0.90, 0.80], [0.22, 0.16, 0.11]),
        "golden" => ([0.84, 0.61, 0.31], [0.94, 0.82, 0.60], [0.45, 0.30, 0.15]),
        "brown" => ([0.38, 0.22, 0.12], [0.56, 0.38, 0.22], [0.22, 0.12, 0.07]),
        "dalmatian" => ([0.96, 0.95, 0.93], [0.90, 0.90, 0.90], [0.05, 0.05, 0.05]),
        "husky" => ([0.52, 0.54, 0.58], [0.96, 0.96, 0.95], [0.10, 0.10, 0.11]),
        _ => ([0.84, 0.61, 0.31], [0.94, 0.82, 0.60], [0.45, 0.30, 0.15]),
    }
}

/// Texture expression for a coat. Masks use the engine-frame anatomy from `lay`, so stripes,
/// bibs, points and spots sit where they belong on the body.
fn coat_program(coat: &str, colors: [[f32; 3]; 3], lay: &Layout, s: f64) -> String {
    let w = |p: Vec3| world(p, s);
    let head_c = w(lay.skull.0);
    let head_r = lay.skull.1.x * s;
    let muzzle_c = w(lay.nose.0);
    let paw_a = w(lay.paws[0].0);
    let paw_b = w(lay.paws[1].0);
    let tail_c = w(lay.tail[1].0);
    let chest_c = w(Vec3::new(0.0, 0.06, 0.13));

    let belly = format!("(1-smoothstep({:.4},{:.4},z))", 0.06 * s, 0.10 * s);
    let back = format!("smoothstep({:.4},{:.4},z)", 0.11 * s, 0.17 * s);
    let stripes = format!("(smoothstep(0.55,0.85,sin(y*150+3*fbm(p*20,3)))*{back})");
    let head = ball_mask(head_c, 0.7 * head_r, head_r);
    let muzzle = ball_mask(muzzle_c, 0.035 * s, 0.05 * s);
    let paws = format!("min(1,{}+{})", ball_mask(paw_a, 0.03 * s, 0.045 * s), ball_mask(paw_b, 0.03 * s, 0.045 * s));
    let tail = ball_mask(tail_c, 0.05 * s, 0.07 * s);
    let chest = ball_mask(chest_c, 0.05 * s, 0.08 * s);

    let [main, light, dark] = colors.map(rgb_expr);
    let mut lines = vec![
        format!("main_c = {main}"),
        format!("light_c = {light}"),
        format!("dark_c = {dark}"),
        "col = main_c".to_string(),
    ];
    let mix = |lines: &mut Vec<String>, colour: &str, mask: &str| lines.push(format!("col = mix(col, {colour}, {mask})"));
    match coat {
        "orange_tabby" | "grey_tabby" => {
            mix(&mut lines, "dark_c", &format!("(0.85*{stripes})"));
            mix(&mut lines, "light_c", &belly);
            mix(&mut lines, "light_c", &muzzle);
            mix(&mut lines, "light_c", &format!("(0.7*{paws})"));
        }
        "tuxedo" => {
            mix(&mut lines, "light_c", &belly);
            mix(&mut lines, "light_c", &chest);
            mix(&mut lines, "light_c", &muzzle);
            mix(&mut lines, "light_c", &paws);
        }
        "calico" => {
            mix(&mut lines, "light_c", "smoothstep(0.55,0.62,fbm(p*4.7,2))");
            mix(&mut lines, "dark_c", "smoothstep(0.6,0.66,fbm(p*3.1,2))");
        }
        "siamese" => {
            mix(&mut lines, "dark_c", &head);
            mix(&mut lines, "dark_c", &paws);
            mix(&mut lines, "dark_c", &tail);
        }
        "golden" | "brown" => {
            mix(&mut lines, "light_c", &belly);
            mix(&mut lines, "light_c", &muzzle);
        }
        "dalmatian" => {
            mix(&mut lines, "dark_c", "smoothstep(0.6,0.66,fbm(p*14,2))");
        }
        "husky" => {
            // white base, grey saddle over the back, white belly and face
            lines.push("col = light_c".to_string());
            mix(&mut lines, "main_c", &back);
            mix(&mut lines, "light_c", &belly);
            mix(&mut lines, "light_c", &muzzle);
        }
        _ => {}
    }
    lines.push("col = mix(col, dark_c, 0.12*fbm(p*60,2))".to_string());
    lines.push("color = col".to_string());
    lines.join("\n")
}

fn coat_material(sp: Species, coat: &str, overrides: &[[f32; 3]], seed: u64, lay: &Layout, s: f64) -> Result<Material, String> {
    let (mut main, mut light, mut dark) = coat_palette(coat);
    if let Some(c) = overrides.first() {
        main = *c;
    }
    if let Some(c) = overrides.get(1) {
        light = *c;
    }
    if let Some(c) = overrides.get(2) {
        dark = *c;
    }
    let src = coat_program(coat, [main, light, dark], lay, s);
    let (mut tex, _, _) = preset("noise").ok_or("creature: missing noise preset")?;
    tex.seed = seed;
    tex.set_expr(&src).map_err(|e| format!("creature: coat '{coat}': {e}"))?;
    Ok(Material {
        name: format!("{}_{coat}", sp.name()),
        color: [main[0], main[1], main[2], 1.0],
        roughness: 0.8,
        texture: Some(Box::new(tex)),
        ..Default::default()
    })
}

fn bones(lay: &Layout, s: f64) -> Vec<BoneSpec> {
    let p = |v: Vec3| world(v, s).to_array();
    let skull_top = lay.skull.0 + Vec3::new(0.0, 0.0, lay.skull.1.z);
    let mut out: Vec<BoneSpec> = vec![
        ("spine".into(), p(lay.body[0].0), p(lay.body[2].0), String::new()),
        ("neck".into(), p(lay.body[2].0), p(lay.body[3].0), "spine".into()),
        ("head".into(), p(lay.body[3].0), p(skull_top), "neck".into()),
    ];
    if lay.tail.len() >= 5 {
        out.push(("tail1".into(), p(lay.tail[0].0), p(lay.tail[2].0), "spine".into()));
        out.push(("tail2".into(), p(lay.tail[2].0), p(lay.tail[4].0), "tail1".into()));
    }
    for (name, leg) in [("legL", &lay.legs[0]), ("legR", &lay.legs[1])] {
        out.push((name.into(), p(leg[0].0), p(leg[2].0), "spine".into()));
    }
    out
}

/// Build one creature as a single mesh with its own materials. Returns the mesh, or an error
/// naming the valid species, poses or coats.
pub fn creature(c: &CreatureSpec<'_>, op_id: u32) -> Result<PolyMesh, String> {
    let sp = Species::parse(c.species)?;
    if !POSES.contains(&c.pose) {
        return Err(format!("creature: unknown pose '{}'; valid: {}", c.pose, POSES.join(", ")));
    }
    if !(c.size.is_finite() && c.size > 0.0 && c.size <= 1.0e3) {
        return Err("creature: size must be a positive number".into());
    }
    let coat = c.coat.unwrap_or(sp.default_coat());
    if !sp.coats().contains(&coat) {
        return Err(format!("creature: unknown coat '{coat}' for {}; valid: {}", sp.name(), sp.coats().join(", ")));
    }
    let s = c.size * sp.scale();
    let standing = c.pose == "standing";
    let lay = match (sp.is_dog(), standing) {
        (true, true) => dog_standing(sp.head_k(), sp.leg_k()),
        (true, false) => dog_layout(sp.head_k(), sp.leg_k()),
        (false, true) => cat_standing(sp.head_k(), sp.leg_k()),
        (false, false) => cat_layout(sp.head_k(), sp.leg_k()),
    };
    let w = |p: Vec3| world(p, s);

    // soft body: spheres and chains that blend melts into one skin
    let mut blobs: Vec<PolyMesh> = Vec::new();
    for &(centre, radii) in lay.haunches.iter().chain(&lay.paws).chain(&lay.cheeks) {
        blobs.push(ellipsoid_mesh(w(centre), Vec3::new(radii.x * s, radii.y * s, radii.z * s), op_id));
    }
    let (sc, sr) = lay.skull;
    blobs.push(ellipsoid_mesh(w(sc), Vec3::new(sr.x * s, sr.y * s, sr.z * s), op_id));
    let chain = |pts: &[(Vec3, f64)]| -> Vec<(Vec3, f64)> { pts.iter().map(|&(p, r)| (w(p), r * s)).collect() };
    let mut limbs: Vec<Vec<(Vec3, f64)>> = vec![chain(&lay.body), chain(&lay.tail)];
    limbs.extend(lay.legs.iter().map(|l| chain(l)));
    if !lay.muzzle.is_empty() {
        limbs.push(chain(&lay.muzzle));
    }
    limbs.extend(lay.floppy_ears.iter().map(|l| chain(l)));
    let mut add: Vec<Shape> = blobs.iter().map(Shape::Mesh).collect();
    add.extend(limbs.iter().map(|l| Shape::Limb(l.as_slice())));
    let melted = blend(&add, &[], 0.011 * s, 130, op_id)?;

    let mut skin = budget(&melted, c.tris.unwrap_or(sp.default_tris()), op_id)?;
    let coat_mat = coat_material(sp, coat, &c.colors, c.seed, &lay, s)?;
    skin.materials = vec![coat_mat.clone()];
    for f in &mut skin.faces {
        f.mat_id = 0;
    }

    // sharp parts and the face, each with its own material, placed against the finished skin
    let name = sp.name();
    let dog = sp.is_dog();
    let iris = material(format!("{name}_eye"), if dog { [0.24, 0.14, 0.07] } else { [0.42, 0.62, 0.22] }, 0.25);
    let pupil_m = material(format!("{name}_pupil"), [0.02, 0.02, 0.02], 0.3);
    let glint_m = material(format!("{name}_glint"), [1.0, 1.0, 1.0], 0.1);
    let nose_m = material(format!("{name}_nose"), if dog { [0.05, 0.04, 0.04] } else { [0.92, 0.52, 0.56] }, 0.4);
    let ear_inner_m = material(format!("{name}_ear_inner"), [0.92, 0.55, 0.58], 0.6);
    let mouth_m = material(format!("{name}_mouth"), [0.08, 0.05, 0.05], 0.5);
    let whisker_m = material(format!("{name}_whisker"), [0.95, 0.93, 0.90], 0.5);
    let down = Vec3::new(0.0, -1.0, 0.0);

    let mut parts: Vec<PolyMesh> = Vec::new();
    for &(ec, er) in &lay.eyes {
        let r = er * s;
        let mut eye = ball_mesh(w(ec), r, op_id);
        stick_to_mesh(&mut eye, &skin, down, 0.3)?;
        let ctr = centroid(&eye);
        // the round dog pupil must stand proud of the iris, or the union swallows it
        let (pupil_r, pupil_sink) = if dog {
            (Vec3::new(0.55 * r, 0.4 * r, 0.55 * r), 0.1)
        } else {
            (Vec3::new(0.42 * 0.9 * r, 0.3 * r, 1.1 * 0.9 * r), 0.45)
        };
        let mut pupil = ellipsoid_mesh(ctr, pupil_r, op_id);
        stick_to_mesh(&mut pupil, &eye, down, pupil_sink)?;
        let mut glint = ball_mesh(ctr + Vec3::new(0.3 * r, 0.0, 0.35 * r), 0.25 * r, op_id);
        stick_to_mesh(&mut glint, &eye, down, 0.3)?;
        parts.push(tint(eye, &iris));
        parts.push(tint(pupil, &pupil_m));
        parts.push(tint(glint, &glint_m));
    }
    let (nc, nr) = lay.nose;
    let mut nose = ball_mesh(w(nc), nr * s, op_id);
    stick_to_mesh(&mut nose, &skin, down, 0.3)?;
    parts.push(tint(nose, &nose_m));

    if !dog {
        for &(base, tip, r) in &lay.ears {
            parts.push(tint(ellipse_frustum(w(base), w(tip), r * s, 0.0012 * s, 0.45, 12, op_id), &coat_mat));
            let off = Vec3::new(0.0, -0.012 * s, 0.0);
            parts.push(tint(
                ellipse_frustum(w(base) + off, w(tip) + off, r * s * 0.6, 0.0006 * s, 0.3, 12, op_id),
                &ear_inner_m,
            ));
        }
        parts.push(tint(
            ellipse_frustum(w(Vec3::new(0.0, 0.10, 0.315)), w(Vec3::new(0.0, 0.10, 0.300)), 0.0022 * s, 0.0018 * s, 1.0, 6, op_id),
            &mouth_m,
        ));
        for sx in [-1.0, 1.0] {
            for i in 0..3 {
                let row = (i as f64 - 1.0) * 0.012;
                let base = Vec3::new(sx * 0.025, 0.112, 0.33 - 0.008 * i as f64);
                let tip = base + Vec3::new(sx * 0.055, 0.02, row * 0.8);
                parts.push(tint(ellipse_frustum(w(base), w(tip), 0.0011 * s, 0.0006 * s, 1.0, 5, op_id), &whisker_m));
            }
        }
    }

    let mut out = skin;
    for p in &parts {
        out = boolean_op(&out, p, BoolOp::Union, None, op_id)?;
    }
    if c.rig {
        rig_mesh(&mut out, &bones(&lay, s))?;
    }
    Ok(out)
}

/// Tiny deterministic generator (splitmix64) for scattering fur.
struct Rng(u64);

impl Rng {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// True for faces that belong to the face (eyes, pupils, glints, nose). Fur keeps off them.
fn is_face_material(name: &str) -> bool {
    ["_eye", "_pupil", "_glint", "_nose"].iter().any(|s| name.ends_with(s))
}

/// Connected groups of face-material faces (an eye with its pupil and glint, the nose) as
/// `(centre, radius)`: the centroid of the group's vertices and their largest distance from it.
fn face_clusters(mesh: &PolyMesh, is_face: &dyn Fn(usize) -> bool) -> Vec<(Vec3, f64)> {
    let faces: Vec<usize> = (0..mesh.faces.len()).filter(|&fi| is_face(fi)).collect();
    let mut seen = vec![false; faces.len()];
    let mut out = Vec::new();
    for start in 0..faces.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut verts: Vec<usize> = Vec::new();
        while let Some(k) = stack.pop() {
            let fv = &mesh.faces[faces[k]].verts;
            verts.extend(fv.iter().copied());
            for other in 0..faces.len() {
                if !seen[other] && mesh.faces[faces[other]].verts.iter().any(|v| fv.contains(v)) {
                    seen[other] = true;
                    stack.push(other);
                }
            }
        }
        verts.sort_unstable();
        verts.dedup();
        let count = verts.len().max(1) as f64;
        let centre = verts.iter().fold(Vec3::ZERO, |acc, &v| acc + mesh.verts[v]) * (1.0 / count);
        let radius = verts.iter().map(|&v| (mesh.verts[v] - centre).len()).fold(0.0, f64::max);
        out.push((centre, radius));
    }
    out
}

/// Scatter `count` thin tufts over the surface of `mesh`, area-weighted, lying backwards and
/// down along the skin and lifted a little. Tufts take the colour of the skin they grow from and
/// avoid the face (materials ending in eye, pupil, glint or nose) and the `exclude` spheres. The
/// result is an open surface.
pub fn fur(mesh: &PolyMesh, length: f64, count: usize, seed: u64, exclude: &[(Vec3, f64)], op_id: u32) -> Result<PolyMesh, String> {
    if !(length.is_finite() && length > 0.0 && length <= 1.0) {
        return Err("fur: length must be a positive distance in model units".into());
    }
    if count == 0 || count > 500_000 {
        return Err("fur: count must be between 1 and 500000".into());
    }
    let is_face = |fi: usize| {
        let id = mesh.faces[fi].mat_id as usize;
        mesh.materials.get(id).is_some_and(|m| is_face_material(&m.name))
    };
    // Keep off each eye (with its pupil and glint) and the nose: 2.2 radii of the face part.
    let mut avoid: Vec<(Vec3, f64)> = exclude.to_vec();
    // keep each face feature clear by its own size plus a tuft's length, so no tuft rooted
    // beside a small feature (the nose) can lie across it
    avoid.extend(face_clusters(mesh, &is_face).into_iter().map(|(c, r)| (c, r + (1.2 * r).max(1.2 * length))));
    // triangles that may carry tufts, with cumulative area for area-weighted sampling
    let mut tris: Vec<(usize, [Vec3; 3])> = Vec::new();
    let mut cum: Vec<f64> = Vec::new();
    let mut total = 0.0;
    for fi in 0..mesh.faces.len() {
        if is_face(fi) {
            continue;
        }
        for [a, b, c] in mesh.triangulate_face(fi) {
            let t = [mesh.verts[a], mesh.verts[b], mesh.verts[c]];
            let area = 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).len();
            if area > 0.0 && area.is_finite() {
                total += area;
                cum.push(total);
                tris.push((fi, t));
            }
        }
    }
    if tris.is_empty() {
        return Err("fur: the mesh has no surface to grow fur on".into());
    }

    let mut rng = Rng(seed);
    let mut out = PolyMesh::new();
    // tuft roots keep at least 0.45 of a tuft length apart, so tufts never cross their neighbours
    let spacing = 0.45 * length;
    let cell = |p: Vec3| ((p.x / spacing).floor() as i64, (p.y / spacing).floor() as i64, (p.z / spacing).floor() as i64);
    let mut grid: HashMap<(i64, i64, i64), Vec<Vec3>> = HashMap::new();
    // Each skin material gets a lighter twin for the upper blade of a tuft.
    // A bare skin (no materials) still gets a fur material, so its tips can be lighter too.
    let skin_materials = if mesh.materials.is_empty() {
        vec![Material { name: "fur".into(), ..Material::default() }]
    } else {
        mesh.materials.clone()
    };
    out.materials = skin_materials.clone();
    let mut tip_of: Vec<u16> = Vec::with_capacity(skin_materials.len());
    for m in &skin_materials {
        tip_of.push(out.materials.len() as u16);
        let mut tip = m.clone();
        tip.name = format!("{}_tip", m.name);
        for c in &mut tip.color[..3] {
            *c += (1.0 - *c) * 0.25;
        }
        out.materials.push(tip);
    }
    // Shading normal of each tuft vertex: the skin normal, so tufts light like the surface.
    let mut shading: Vec<(usize, Vec3)> = Vec::new();
    let back_down = Vec3::new(0.0, 1.0, -1.0).normalized();
    let mut accepted = 0usize;
    let mut attempts = 0usize;
    while accepted < count && attempts < count.saturating_mul(50) {
        attempts += 1;
        let pick = rng.next_f64() * total;
        let idx = cum.partition_point(|&c| c < pick).min(tris.len() - 1);
        let (fi, [a, b, c]) = tris[idx];
        let (r1, r2) = (rng.next_f64(), rng.next_f64());
        let su = r1.sqrt();
        let p = a * (1.0 - su) + b * (su * (1.0 - r2)) + c * (su * r2);
        let n = (b - a).cross(c - a).normalized();
        if avoid.iter().any(|&(q, r)| (p - q).len() < r) {
            continue;
        }
        let root = p + n * (0.05 * length);
        let key = cell(root);
        let crowded = (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                (-1..=1).any(|dz| {
                    grid.get(&(key.0 + dx, key.1 + dy, key.2 + dz))
                        .is_some_and(|near| near.iter().any(|&q| (q - root).len() < spacing))
                })
            })
        });
        if crowded {
            continue;
        }
        let mut t = back_down - n * back_down.dot(n);
        if t.len_sq() < 1e-10 {
            t = Vec3::new(1.0, 0.0, 0.0) - n * n.x;
        }
        let t = t.normalized();
        let dir = (t * 0.9 + n * 0.15).normalized();
        let len = length * (0.6 + 0.8 * rng.next_f64());
        let side = dir.cross(n).normalized();
        let width = length * 0.1 * (0.7 + 0.6 * rng.next_f64());
        // A tuft whose tip would end inside an excluded zone is dropped too, not only one rooted there.
        let tip_pos = root + dir * len;
        if avoid.iter().any(|&(q, r)| (tip_pos - q).len() < r) {
            continue;
        }
        grid.entry(key).or_default().push(root);
        // a bent blade: root edge A-B, a lifted middle M and the tip T. The root triangle A-B-M takes
        // the skin colour; the upper two triangles on the shared edge M-T take the lighter tip colour.
        let va = out.add_vert(root + side * (width * 0.5));
        let vb = out.add_vert(root - side * (width * 0.5));
        let vm = out.add_vert(root + dir * (len * 0.5) + n * (len * 0.2));
        let vt = out.add_vert(root + dir * len);
        let mat = mesh.faces[fi].mat_id;
        let tip_mat = tip_of.get(mat as usize).copied().unwrap_or(mat);
        for (verts, m) in [([va, vb, vm], mat), ([va, vm, vt], tip_mat), ([vb, vt, vm], tip_mat)] {
            let id = out.add_face(SmallVec::<[usize; 4]>::from_slice(&verts), op_id, None);
            out.faces[id].mat_id = m;
        }
        shading.extend([va, vb, vm, vt].map(|v| (v, n)));
        accepted += 1;
    }
    out.shading_normals = vec![None; out.verts.len()];
    for (v, nn) in shading {
        out.shading_normals[v] = Some(nn);
    }
    if accepted * 10 < count * 9 {
        return Err(format!(
            "fur: only {accepted} of {count} tufts fit without crowding (lower count or length)"
        ));
    }
    for m in &mut out.materials {
        m.double_sided = true;
    }
    out.open_surface = true;
    Ok(out)
}
