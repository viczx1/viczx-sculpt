//! viczx-sculpt: `stick()` seats small parts on a surface, and an `add()` that adds nothing visible warns.
use viczx_sculpt_core::{MeshInvariants, Scene};
use viczx_sculpt_lang::{eval_script, Dialect};

fn run(src: &str) -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    eval_script(&mut s, Dialect::Pipe, src).unwrap_or_else(|e| panic!("{src} -> {e}"));
    s
}

#[test]
fn stick_seats_a_part_on_the_surface_it_faces() {
    // a ball of radius 1 at the origin; an eye placed far in front (y = -5) lands on its front surface
    let s = run("head = sphere(1, segs=48)\neye = sphere(0.1, at=(0, -5, 0)) | stick(head, dir=(0,-1,0), sink=0)");
    let eye = MeshInvariants::compute(s.get_part("eye").unwrap());
    let centre_y = (eye.bbox_min[1] + eye.bbox_max[1]) / 2.0;
    assert!((centre_y + 1.0).abs() < 0.02, "eye centre y = {centre_y}, want about -1");
}

#[test]
fn stick_without_a_hit_explains_what_to_do() {
    let mut s = Scene::new();
    let e = eval_script(&mut s, Dialect::Pipe, "head = sphere(1)\neye = sphere(0.1, at=(5, 0, 0)) | stick(head, dir=(0,-1,0))")
        .unwrap_err();
    assert!(e.contains("never meets the base"), "{e}");
}

#[test]
fn adding_a_buried_shape_warns_and_a_visible_one_does_not() {
    let buried = run("a = sphere(1) | add(sphere(0.2))");
    assert!(buried.eval_warnings.iter().any(|w| w.contains("entirely inside the part")), "{:?}", buried.eval_warnings);
    let visible = run("a = sphere(1) | add(sphere(0.2, at=(0, -1, 0)))");
    assert!(!visible.eval_warnings.iter().any(|w| w.contains("entirely inside")), "{:?}", visible.eval_warnings);
}
