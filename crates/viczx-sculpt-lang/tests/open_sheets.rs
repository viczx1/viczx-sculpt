//! Single-sided open surfaces (`plane`, `sheet(..., t=0)`) pass strict mode, export double-sided,
//! and are refused as boolean operands.

use serde_json::Value;
use viczx_sculpt_core::Scene;
use viczx_sculpt_lang::{eval_script, Dialect};

fn glb_json(glb: &[u8]) -> Value {
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("glb json chunk")
}

fn strict_scene() -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    s
}

#[test]
fn open_plane_passes_strict_and_exports_double_sided() {
    let mut s = strict_scene();
    let src = "leaf = plane(1, 0.5) | rot(30, 0, 0) | mat(\"leaf\", color=(0.2, 0.6, 0.2))";
    eval_script(&mut s, Dialect::Pipe, src).expect("open plane must pass strict mode");
    let bytes = s.export_mesh_bytes(s.get_part("leaf").unwrap(), "glb").unwrap();
    let json = glb_json(&bytes);
    let mats = json["materials"].as_array().expect("materials present");
    assert!(mats.iter().any(|m| m["doubleSided"] == Value::Bool(true)), "{json}");
}

#[test]
fn open_sheet_t0_is_single_sided_and_strict_ok() {
    let mut s = strict_scene();
    let src = "s = sheet([[(0,0,0),(1,0,0)],[(0,1,0),(1,1,0)]], t=0)";
    eval_script(&mut s, Dialect::Pipe, src).expect("sheet(t=0) must pass strict mode");
    let part = s.get_part("s").unwrap();
    assert!(part.open_surface);
    assert_eq!(part.faces.len(), 1);
}

#[test]
fn boolean_with_open_surface_operand_is_refused() {
    let mut s = strict_scene();
    let err = eval_script(&mut s, Dialect::Pipe, "x = box(1,1,1) | cut(plane(2,2))").unwrap_err();
    assert!(err.contains("open surfaces cannot be used in add/cut/intersect"), "{err}");
}

#[test]
fn strict_closed_solid_still_rejected_when_empty() {
    // Existing strict behaviour is unchanged for closed solids.
    let mut s = strict_scene();
    assert!(eval_script(&mut s, Dialect::Pipe, "x = box(1,1,1) | cut(box(2,2,2))").is_err());
}
