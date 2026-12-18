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

    // Seated figures drop the whole upper body to chair height; feet stay on the floor.
    let drop = if matches!(pose, Pose::Sit) { 0.23 } else { 0.0 };
    let u = |x: f64, y: f64, z: f64| p(x, y, z - drop);
    let rl = |v: f64| v * h * bk.sqrt();

    // Torso, neck, chest depth, shoulder and hip bars (for width), nose.
    let mut limbs: Vec<Vec<(Vec3, f64)>> = vec![
        vec![(u(0.0, 0.0, 0.50), r(0.11)), (u(0.0, 0.0, 0.62), r(0.092)), (u(0.0, 0.0, 0.74), r(0.115)), (u(0.0, 0.0, 0.82), r(0.09))],
        vec![(u(0.0, 0.0, 0.83), rl(0.048)), (u(0.0, 0.005, 0.90), rl(0.044))],
        vec![(u(0.0, 0.03, 0.71), r(0.09)), (u(0.0, 0.03, 0.79), r(0.08))],
        vec![(u(-0.15, 0.0, 0.805), rl(0.058)), (u(0.15, 0.0, 0.805), rl(0.058))],
        vec![(u(-0.085, 0.0, 0.50), r(0.085)), (u(0.085, 0.0, 0.50), r(0.085))],
        vec![(u(0.0, 0.062, 0.945), r(0.012)), (u(0.0, 0.084, 0.928), r(0.011))],
    ];

    for sx in [-1.0, 1.0] {
        let x = |v: f64| sx * v;
        // Arm: shoulder, elbow, wrist, fingertips.
        let (elbow, wrist, tip) = match pose {
            Pose::T => (u(x(0.38), 0.0, 0.81), u(x(0.58), 0.0, 0.81), u(x(0.66), 0.0, 0.81)),
            Pose::Sit => (u(x(0.20), 0.06, 0.60), u(x(0.15), 0.22, 0.52), u(x(0.13), 0.28, 0.51)),
            Pose::Stand => (u(x(0.21), 0.0, 0.60), u(x(0.21), 0.02, 0.46), u(x(0.22), 0.05, 0.37)),
        };
        let shoulder = u(x(0.16), 0.0, 0.80);
        limbs.push(vec![(shoulder, rl(0.05)), (elbow, rl(0.038)), (wrist, rl(0.028))]);
        limbs.push(vec![(wrist, rl(0.03)), (tip, rl(0.026))]);

        // Leg: hip, thigh, knee, calf, ankle, toes.
        let hip = u(x(0.09), 0.0, 0.50);
        let (thigh, knee, calf, ankle, toe) = match pose {
            Pose::Sit => (p(x(0.09), 0.12, 0.275), p(x(0.09), 0.25, 0.27), p(x(0.09), 0.26, 0.17), p(x(0.09), 0.25, 0.05), p(x(0.09), 0.37, 0.02)),
            _ => (p(x(0.09), 0.0, 0.40), p(x(0.085), 0.0, 0.27), p(x(0.085), -0.01, 0.17), p(x(0.085), 0.0, 0.05), p(x(0.085), 0.13, 0.02)),
        };
        limbs.push(vec![(hip, rl(0.078)), (thigh, rl(0.07)), (knee, rl(0.048)), (calf, rl(0.05)), (ankle, rl(0.033))]);
        limbs.push(vec![(ankle, rl(0.035)), (toe, rl(0.03))]);
    }

    let mut head = make_sphere(0.068 * h * bk.sqrt(), 24, 16, op_id);
    head.translate(u(0.0, 0.0, 0.935));
    let mut eyes = Vec::new();
    for sx in [-1.0, 1.0] {
        let mut e = make_sphere(0.013 * h, 10, 8, op_id);
        e.translate(u(sx * 0.027, 0.058, 0.948));
        eyes.push(e);
    }

    let add: Vec<Shape<'_>> = limbs.iter().map(|l| Shape::Limb(l)).chain(std::iter::once(Shape::Mesh(&head))).collect();
    let cut: Vec<Shape<'_>> = eyes.iter().map(Shape::Mesh).collect();
    blend(&add, &cut, 0.02 * h, 96, op_id)
}
