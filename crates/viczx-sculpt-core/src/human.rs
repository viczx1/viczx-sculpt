//! `human(...)`: a single smooth human figure. Limbs and torso are rounded-cone chains blended
//! into one skin (the same engine as `creature`), with a head, nose, eye sockets, hands and feet.
//! Joint positions are given in units of body height and scaled by `height`.

use crate::blend::{blend, Shape};
use crate::math::Vec3;
use crate::mesh::PolyMesh;
use crate::primitives::make_sphere;

#[derive(Clone, Copy, PartialEq)]
pub enum Pose {
    Stand,
    Sit,
    T,
}

pub fn parse_pose(name: &str) -> Result<Pose, String> {
    match name {
        "stand" | "standing" => Ok(Pose::Stand),
        "sit" | "sitting" => Ok(Pose::Sit),
        "t" | "T" => Ok(Pose::T),
        other => Err(format!("human pose '{other}' is not known; use \"stand\", \"sit\" or \"t\"")),
    }
}

pub fn build_scale(build: &str) -> Result<f64, String> {
    match build {
        "slim" => Ok(0.88),
        "average" => Ok(1.0),
        "heavy" => Ok(1.18),
        other => Err(format!("human build '{other}' is not known; use \"slim\", \"average\" or \"heavy\"")),
    }
}

pub fn human(height: f64, build: &str, pose: &str, op_id: u32) -> Result<PolyMesh, String> {
    if !(height.is_finite() && height > 0.1 && height <= 10.0) {
        return Err("human height must be between 0.1 and 10".into());
    }
    let bk = build_scale(build)?;
    let pose = parse_pose(pose)?;
    let h = height;
    let p = |x: f64, y: f64, z: f64| Vec3::new(x * h, y * h, z * h);
    let r = |v: f64| v * h * bk;

    let mut limbs: Vec<Vec<(Vec3, f64)>> = Vec::new();
    // Torso and neck: pelvis up to the shoulder line.
    limbs.push(vec![(p(0.0, 0.0, 0.50), r(0.105)), (p(0.0, 0.0, 0.63), r(0.095)), (p(0.0, 0.0, 0.75), r(0.115)), (p(0.0, 0.0, 0.83), r(0.085))]);
    limbs.push(vec![(p(0.0, 0.0, 0.83), r(0.05)), (p(0.0, 0.005, 0.90), r(0.045))]);
    // Chest and hips are flatter than they are deep; a second, forward-shifted ring thickens the front.
    limbs.push(vec![(p(0.0, 0.03, 0.72), r(0.09)), (p(0.0, 0.03, 0.80), r(0.08))]);
    // Nose.
    limbs.push(vec![(p(0.0, 0.062, 0.945), r(0.012)), (p(0.0, 0.084, 0.928), r(0.011))]);

    for sx in [-1.0, 1.0] {
        let x = |v: f64| sx * v;
        // Arm: shoulder, elbow, wrist, fingertips.
        let (elbow, wrist, tip) = match pose {
            Pose::T => (p(x(0.38), 0.0, 0.81), p(x(0.58), 0.0, 0.81), p(x(0.66), 0.0, 0.81)),
            Pose::Sit => (p(x(0.20), 0.06, 0.60), p(x(0.17), 0.20, 0.50), p(x(0.16), 0.25, 0.47)),
            Pose::Stand => (p(x(0.21), 0.0, 0.60), p(x(0.21), 0.02, 0.46), p(x(0.22), 0.05, 0.36)),
        };
        let shoulder = p(x(0.15), 0.0, 0.81);
        limbs.push(vec![(shoulder, r(0.05)), (elbow, r(0.042)), (wrist, r(0.03))]);
        limbs.push(vec![(wrist, r(0.03)), (tip, r(0.03))]);

        // Leg: hip, knee, ankle, toes.
        let hip = p(x(0.09), 0.0, 0.50);
        let (knee, ankle, toe) = match pose {
            Pose::Sit => (p(x(0.09), 0.25, 0.48), p(x(0.09), 0.25, 0.05), p(x(0.09), 0.37, 0.02)),
            _ => (p(x(0.09), 0.0, 0.27), p(x(0.09), 0.0, 0.05), p(x(0.09), 0.13, 0.02)),
        };
        limbs.push(vec![(hip, r(0.075)), (knee, r(0.05)), (ankle, r(0.035))]);
        limbs.push(vec![(ankle, r(0.035)), (toe, r(0.03))]);
    }

    let mut head = make_sphere(0.068 * h * bk.sqrt(), 24, 16, op_id);
    head.translate(p(0.0, 0.0, 0.935));
    let mut eyes = Vec::new();
    for sx in [-1.0, 1.0] {
        let mut e = make_sphere(0.013 * h, 10, 8, op_id);
        e.translate(p(sx * 0.027, 0.058, 0.948));
        eyes.push(e);
    }

    let add: Vec<Shape<'_>> = limbs.iter().map(|l| Shape::Limb(l)).chain(std::iter::once(Shape::Mesh(&head))).collect();
    let cut: Vec<Shape<'_>> = eyes.iter().map(Shape::Mesh).collect();
    blend(&add, &cut, 0.02 * h, 96, op_id)
}
