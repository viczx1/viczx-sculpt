use viczx_sculpt_core::curves::offset_polygon_2d;
use viczx_sculpt_core::export::export_mesh_bytes_with_unit;
use viczx_sculpt_core::hull::convex_hull;
use viczx_sculpt_core::invariants::MeshInvariants;
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::primitives::{make_box, make_torus};
use viczx_sculpt_core::units::Unit;

fn shoelace(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        .abs()
        * 0.5
}

#[test]
fn hull_of_torus_is_watertight_and_encloses_torus_volume() {
    let (major, minor) = (2.0, 0.5);
    let torus = make_torus(major, minor, 32, 16, 1);
    let torus_inv = MeshInvariants::compute(&torus);
    let torus_vol = 2.0 * std::f64::consts::PI.powi(2) * major * minor * minor;

    let hull = convex_hull(&torus.verts, 2).expect("hull of torus");
    let inv = MeshInvariants::compute(&hull);
    assert!(inv.watertight, "hull must be watertight");
    assert_eq!(inv.non_manifold_edges, 0);
    assert!(inv.signed_volume > 0.0, "hull winding must be outward");
    assert!(
        inv.volume > torus_vol.max(torus_inv.volume.abs()),
        "hull volume {} should exceed torus volume {}",
        inv.volume,
        torus_vol
    );
}

#[test]
fn hull_rejects_coplanar_input() {
    let pts = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
    ];
    let err = convex_hull(&pts, 1).unwrap_err();
    assert!(err.contains("4 non-coplanar"), "unexpected error: {err}");
}

#[test]
fn offset_unit_square_outward_is_miter_area() {
    let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let grown = offset_polygon_2d(&square, 0.1).unwrap();
    let area = shoelace(&grown);
    assert!((area - 1.44).abs() < 1e-9, "miter offset area was {area}");
    assert_eq!(grown.len(), 4, "miter corners should not bevel for a square");
}

#[test]
fn dxf_of_box_has_layers_and_lines() {
    let bx = make_box(2.0, 1.0, 1.0, 1);
    let bytes = export_mesh_bytes_with_unit(&bx, "dxf", Unit::Millimeter).expect("dxf export");
    let text = String::from_utf8(bytes).expect("dxf is ASCII");
    for needle in ["SECTION", "LINE", "TOP", "FRONT", "RIGHT"] {
        assert!(text.contains(needle), "DXF missing '{needle}'");
    }
}
