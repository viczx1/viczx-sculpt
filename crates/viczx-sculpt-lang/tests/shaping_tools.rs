//! viczx-sculpt: general shaping tools (`rings`, `smooth_profile`, `displace(expr=)`, `ribs`, `wrap`).
use viczx_sculpt_core::curves::smooth_profile;
use viczx_sculpt_core::{PolyMesh, Scene};
use viczx_sculpt_lang::{eval_script, Dialect};

fn run(src: &str) -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    eval_script(&mut s, Dialect::Pipe, src).unwrap_or_else(|e| panic!("{src} -> {e}"));
    s
}

fn part<'a>(s: &'a Scene, name: &str) -> &'a PolyMesh {
    s.get_part(name).expect("part exists")
}

#[test]
fn smooth_profile_keeps_endpoints_and_adds_samples() {
    let pts = [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)];
    let out = smooth_profile(&pts, 4, false).expect("valid profile");
    assert_eq!(out.len(), (pts.len() - 1) * 4 + 1, "samples per span plus the end point");
    assert_eq!(out[0], pts[0], "first point is kept exactly");
    assert_eq!(out[out.len() - 1], pts[2], "last point is kept exactly");
    assert!(out.iter().any(|p| (p.0 - 1.0).abs() > 0.2), "curve bulges between the input points");
}

#[test]
fn smooth_profile_works_as_a_revolve_profile() {
    let s = run("vase = revolve(smooth_profile([(1,0),(1.2,0.5),(0.8,1)], segs=6), segs=32)");
    assert!(part(&s, "vase").signed_volume() > 0.0);
}

#[test]
fn squarer_superellipse_has_a_larger_section() {
    let circle = run("a = rings([(0,1,1),(1,1,1)], n=2, segs=64)");
    let square = run("a = rings([(0,1,1),(1,1,1)], n=8, segs=64)");
    let v2 = part(&circle, "a").signed_volume().abs();
    let v8 = part(&square, "a").signed_volume().abs();
    assert!(v8 > v2 * 1.1, "n=8 volume {v8} should clearly exceed n=2 volume {v2}");
}

#[test]
fn rings_is_watertight_with_and_without_caps_and_round_caps() {
    run("a = rings([(0,1,1),(0.5,1,0.8),(1,0.7,0.7)], n=2.6, segs=48)");
    run("a = rings([(0,1,1),(1,1,1)], n=4, segs=32, cap=true, smooth=2)");
    run("a = rings([(0,0.5,0.5),(1,0.5,0.5)], n=3, segs=32, round_caps=true)");
}

#[test]
fn rings_rejects_non_increasing_heights() {
    let mut s = Scene::new();
    let err = eval_script(&mut s, Dialect::Pipe, "a = rings([(1,1,1),(0,1,1)])").expect_err("z must increase");
    assert!(err.contains("increasing z"), "{err}");
}

#[test]
fn displace_expr_zero_height_only_adds_vertices() {
    let base = run("b = box(1, 1, 1)");
    let zero = run("b = box(1, 1, 1) | displace(expr=\"height = 0\", subdiv=1)");
    let (vb, vz) = (part(&base, "b"), part(&zero, "b"));
    assert!(vz.verts.len() > vb.verts.len(), "subdivision adds vertices");
    assert!((vz.signed_volume() - vb.signed_volume()).abs() < 1e-9, "geometry unchanged");
}

#[test]
fn displace_expr_positive_height_grows_the_volume() {
    let base = run("b = box(1, 1, 1)");
    let grown = run("b = box(1, 1, 1) | displace(expr=\"height = 0.1\", subdiv=1)");
    let (vb, vg) = (part(&base, "b").signed_volume(), part(&grown, "b").signed_volume());
    assert!(vg > vb + 0.1, "grown volume {vg} vs base {vb}");
}

#[test]
fn displace_expr_requires_a_height_output() {
    let mut s = Scene::new();
    let err = eval_script(&mut s, Dialect::Pipe, "b = box(1,1,1) | displace(expr=\"color = rgb(1,0,0)\")")
        .expect_err("height output required");
    assert!(err.contains("must assign height"), "{err}");
}

#[test]
fn ribs_cut_volume_and_stay_watertight() {
    let plain = run("body = rings([(0,1,1),(0.125,1,1),(0.25,1,1),(0.375,1,1),(0.5,1,1),(0.625,1,1),(0.75,1,1),(0.875,1,1),(1,1,1)], n=2, segs=64)");
    let ribbed = run("body = rings([(0,1,1),(0.125,1,1),(0.25,1,1),(0.375,1,1),(0.5,1,1),(0.625,1,1),(0.75,1,1),(0.875,1,1),(1,1,1)], n=2, segs=64) | ribs(12, 0.05, z0=0.2, z1=0.8)");
    let (v0, v1) = (part(&plain, "body").signed_volume(), part(&ribbed, "body").signed_volume());
    assert!(v1 < v0 - 1e-3, "grooves remove material: {v1} vs {v0}");
}

#[test]
fn wrap_puts_a_flat_bar_on_the_cylinder() {
    let r = 0.5;
    let s = run(&format!("bar = box(2, 0.2, 0.01) | wrap({r})"));
    let bar = part(&s, "bar");
    for v in &bar.verts {
        let d = (v.x * v.x + v.y * v.y).sqrt();
        assert!((d - r).abs() < 0.01, "vertex at distance {d}, want about {r}");
    }
}

#[test]
fn wrap_rejects_a_flat_piece_wider_than_the_circumference() {
    let mut s = Scene::new();
    let err = eval_script(&mut s, Dialect::Pipe, "bar = box(4, 0.2, 0.01) | wrap(0.5)").expect_err("too wide");
    assert!(err.contains("circumference"), "{err}");
}
