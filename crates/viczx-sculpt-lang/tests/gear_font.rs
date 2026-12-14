//! Helical gears (`gear(..., helix=)`) and TrueType text (`text3d(..., font=)`).
use viczx_sculpt_core::{MeshInvariants, Scene};
use viczx_sculpt_lang::{eval_script, Dialect};

fn part_invariants(code: &str, part: &str) -> MeshInvariants {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, code).unwrap_or_else(|e| panic!("eval failed: {e:?}"));
    let mesh = s.get_part(part).expect("part exists");
    MeshInvariants::compute(mesh)
}

#[test]
fn helical_gear_is_watertight_with_matching_volume() {
    let straight = part_invariants("g = gear(12, module=1, h=4, helix=0)", "g");
    let helical = part_invariants("g = gear(12, module=1, h=4, helix=20)", "g");
    assert!(helical.watertight, "helical gear not watertight");
    assert_eq!(helical.non_manifold_edges, 0);
    assert!(helical.consistent_winding);
    let rel = (helical.volume - straight.volume).abs() / straight.volume;
    assert!(rel < 0.05, "volume differs by {:.2}%", rel * 100.0);
}

#[test]
fn text3d_custom_font_is_watertight_and_widths_follow_glyphs() {
    let font = "C:/Windows/Fonts/arial.ttf";
    if !std::path::Path::new(font).exists() {
        eprintln!("skipping: {font} not found");
        return;
    }
    let ww = part_invariants(&format!("t = text3d(\"WW\", height=1, depth=0.2, font=\"{font}\")"), "t");
    let ii = part_invariants(&format!("t = text3d(\"ii\", height=1, depth=0.2, font=\"{font}\")"), "t");
    assert!(ww.watertight, "WW not watertight");
    assert!(ii.watertight, "ii not watertight");
    let width = |m: &MeshInvariants| m.bbox_max[0] - m.bbox_min[0];
    assert!(width(&ww) > width(&ii) * 2.0, "WW width {} vs ii width {}", width(&ww), width(&ii));
}
