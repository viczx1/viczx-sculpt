//! Architectural pieces: fluted columns, round arches, walls with rectangular openings and
//! gable or hip roofs. Everything is z-up with its base on z = 0 and centred on x/y.

use std::f64::consts::TAU;


use crate::boolean::{boolean_op, BoolOp};
use crate::instancing::Trs;
use crate::math::Vec3;
use crate::mesh::PolyMesh;
use crate::primitives::{make_box, make_cylinder};

fn check_pos(name: &str, vals: &[f64]) -> Result<(), String> {
    if vals.iter().all(|v| v.is_finite() && *v > 1e-9) {
        Ok(())
    } else {
        Err(format!("{name} needs positive, finite dimensions"))
    }
}

/// Round column of radius `r` and height `h`, optionally with `flutes` vertical grooves and a
/// square plinth at the foot.
pub fn column(r: f64, h: f64, flutes: usize, base: bool, op_id: u32) -> Result<PolyMesh, String> {
    check_pos("column", &[r, h])?;
    let mut shaft = make_cylinder(r, h, 32, op_id);
    shaft.translate(Vec3::new(0.0, 0.0, h * 0.5));
    for i in 0..flutes {
        let a = TAU * i as f64 / flutes as f64;
        let mut groove = make_cylinder(r * 0.12, h * 0.8, 12, op_id);
        groove.translate(Vec3::new(r * a.cos(), r * a.sin(), h * 0.5));
        shaft = boolean_op(&shaft, &groove, BoolOp::Difference, None, op_id)?;
    }
    if base {
        let mut plinth = make_box(2.4 * r, 2.4 * r, 0.06 * h, op_id);
        plinth.translate(Vec3::new(0.0, 0.0, 0.03 * h));
        shaft = boolean_op(&shaft, &plinth, BoolOp::Union, None, op_id)?;
    }
    Ok(shaft)
}

/// Block `w` wide, `depth` deep and `h` tall with a round-headed opening. The piers are `thick`
/// wide; the opening is square below its springline and semicircular above it.
pub fn arch(w: f64, h: f64, depth: f64, thick: f64, op_id: u32) -> Result<PolyMesh, String> {
    check_pos("arch", &[w, h, depth, thick])?;
    let ow = w - 2.0 * thick;
    let rs = ow * 0.5;
    let top_skin = thick * 0.5;
    let zs = h - top_skin - rs;
    if ow <= 1e-9 || zs <= 1e-9 {
        return Err("arch: opening does not fit (need w > 2*thick and a taller height)".into());
    }
    let mut block = make_box(w, depth, h, op_id);
    block.translate(Vec3::new(0.0, 0.0, h * 0.5));
    let mut rect = make_box(ow, depth * 3.0, zs, op_id);
    rect.translate(Vec3::new(0.0, 0.0, zs * 0.5));
    let mut out = boolean_op(&block, &rect, BoolOp::Difference, None, op_id)?;
    let arc = make_cylinder(rs, depth * 3.0, 32, op_id);
    let arc = Trs::from_translation_rot_deg_scale(Vec3::new(0.0, 0.0, zs), Vec3::new(90.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)).transform_mesh(&arc);
    out = boolean_op(&out, &arc, BoolOp::Difference, None, op_id)?;
    Ok(out)
}

/// Wall `w` long, `h` tall and `t` thick. Each opening is `(x, z, ow, oh)`: centre `x` measured
/// from the wall centre, bottom edge `z` above the base, width `ow` and height `oh`.
pub fn wall(w: f64, h: f64, t: f64, openings: &[(f64, f64, f64, f64)], op_id: u32) -> Result<PolyMesh, String> {
    check_pos("wall", &[w, h, t])?;
    let mut out = make_box(w, t, h, op_id);
    out.translate(Vec3::new(0.0, 0.0, h * 0.5));
    for &(x, z, ow, oh) in openings {
        check_pos("wall opening", &[ow, oh])?;
        if x.abs() + ow * 0.5 >= w * 0.5 || z < 0.0 {
            return Err(format!("wall opening at x={x}, z={z} does not lie inside the wall"));
        }
        // Extended by half a wall thickness on every side so no cutter face is coplanar with the wall.
        let mut cut = make_box(ow, t * 3.0, oh + t, op_id);
        cut.translate(Vec3::new(x, 0.0, z + oh * 0.5));
        out = boolean_op(&out, &cut, BoolOp::Difference, None, op_id)?;
    }
    Ok(out)
}

/// Roof over a `w` by `d` footprint rising to `h`. `style` is "gable" (ridge along x, triangular
/// ends) or "hip" (four sloped sides meeting at a ridge or apex). The roof is closed with its base.
pub fn roof(w: f64, d: f64, h: f64, style: &str, op_id: u32) -> Result<PolyMesh, String> {
    check_pos("roof", &[w, d, h])?;
    let mut m = PolyMesh::new();
    let (hw, hd) = (w * 0.5, d * 0.5);
    match style {
        "gable" => {
            let p0 = m.add_vert(Vec3::new(-hw, -hd, 0.0));
            let p1 = m.add_vert(Vec3::new(hw, -hd, 0.0));
            let p2 = m.add_vert(Vec3::new(hw, hd, 0.0));
            let p3 = m.add_vert(Vec3::new(-hw, hd, 0.0));
            let q0 = m.add_vert(Vec3::new(-hw, 0.0, h));
            let q1 = m.add_vert(Vec3::new(hw, 0.0, h));
            m.add_face(vec![p0, p3, p2, p1], op_id, None);
            m.add_face(vec![p0, p1, q1, q0], op_id, None);
            m.add_face(vec![p3, q0, q1, p2], op_id, None);
            m.add_face(vec![p0, q0, p3], op_id, None);
            m.add_face(vec![p1, p2, q1], op_id, None);
        }
        "hip" => {
            let l = (hw - hd).max(0.0);
            let p0 = m.add_vert(Vec3::new(-hw, -hd, 0.0));
            let p1 = m.add_vert(Vec3::new(hw, -hd, 0.0));
            let p2 = m.add_vert(Vec3::new(hw, hd, 0.0));
            let p3 = m.add_vert(Vec3::new(-hw, hd, 0.0));
            if l > 1e-9 {
                let rl = m.add_vert(Vec3::new(-l, 0.0, h));
                let rr = m.add_vert(Vec3::new(l, 0.0, h));
                m.add_face(vec![p0, p3, p2, p1], op_id, None);
                m.add_face(vec![p0, p1, rr, rl], op_id, None);
                m.add_face(vec![p2, p3, rl, rr], op_id, None);
                m.add_face(vec![p3, p0, rl], op_id, None);
                m.add_face(vec![p1, p2, rr], op_id, None);
            } else {
                let apex = m.add_vert(Vec3::new(0.0, 0.0, h));
                m.add_face(vec![p0, p3, p2, p1], op_id, None);
                m.add_face(vec![p0, p1, apex], op_id, None);
                m.add_face(vec![p2, p3, apex], op_id, None);
                m.add_face(vec![p3, p0, apex], op_id, None);
                m.add_face(vec![p1, p2, apex], op_id, None);
            }
        }
        other => return Err(format!("roof style '{other}' is not known; use \"gable\" or \"hip\"")),
    }
    m.ensure_outward_winding();
    Ok(m)
}
