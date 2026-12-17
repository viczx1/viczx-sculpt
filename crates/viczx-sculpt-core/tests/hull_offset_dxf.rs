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

/// Proper crossings between non-adjacent edges of a closed outline (cross-product test).
fn has_self_crossing(pts: &[(f64, f64)]) -> bool {
    let n = pts.len();
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b, c, d) = (pts[i], pts[(i + 1) % n], pts[j], pts[(j + 1) % n]);
            let (d1, d2) = (cross(a, b, c), cross(a, b, d));
            let (d3, d4) = (cross(c, d, a), cross(c, d, b));
            if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
                return true;
            }
        }
    }
    false
}

#[test]
fn inward_offset_of_l_shape_drops_folds_or_errors() {
    // Arms are 1 wide. Inset 0.4 leaves a valid L of area 1.24; inset 0.6 erases it.
    let l_shape = [(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (1.0, 1.0), (1.0, 4.0), (0.0, 4.0)];
    let inset = offset_polygon_2d(&l_shape, -0.4).expect("valid inset");
    assert!(!has_self_crossing(&inset), "inset outline crosses itself");
    let area = shoelace(&inset);
    assert!((area - 1.24).abs() < 1e-9, "inset L area was {area}");

    let err = offset_polygon_2d(&l_shape, -0.6).expect_err("shape vanishes");
    assert!(err.contains("removes the whole shape"), "unexpected error: {err}");

    // Sweeping the distance never returns a folded outline.
    for k in 0..30 {
        let d = -0.05 * f64::from(k);
        if let Ok(poly) = offset_polygon_2d(&l_shape, d) {
            assert!(!has_self_crossing(&poly), "fold survived at d={d}");
            assert!(shoelace(&poly) > 0.0 && poly.len() >= 3);
        }
    }
}
