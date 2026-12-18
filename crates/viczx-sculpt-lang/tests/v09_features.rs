//! v0.9 builtins: `scatter`, the architecture kit (`column`, `arch`, `wall`, `roof`) and `human`.
//! Each script must build under strict mode, come out watertight where it is a single solid, and
//! have a bounding box that matches its dimensions.
use viczx_sculpt_core::invariants::MeshInvariants;
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::{PolyMesh, Scene};
use viczx_sculpt_lang::{eval_script, Dialect};

fn build(src: &str) -> Result<Scene, String> {
    let mut scene = Scene::new();
    scene.strict_manifold = true;
    eval_script(&mut scene, Dialect::Pipe, src)?;
    Ok(scene)
}

fn part<'a>(scene: &'a Scene, name: &str) -> &'a PolyMesh {
    scene.get_part(name).expect("part exists").as_ref()
}

fn extent(m: &PolyMesh) -> (Vec3, Vec3) {
    let mut lo = Vec3::new(f64::MAX, f64::MAX, f64::MAX);
    let mut hi = Vec3::new(f64::MIN, f64::MIN, f64::MIN);
    for &p in &m.verts {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn assert_size(m: &PolyMesh, want: [f64; 3]) {
    let (lo, hi) = extent(m);
    let got = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
    for i in 0..3 {
        assert!((got[i] - want[i]).abs() < 0.05 * want[i].max(0.2), "size {got:?} != {want:?}");
    }
}

#[test]
fn column_is_watertight_and_sized() {
    let scene = build("c = column(0.3, 3, flutes=8)").unwrap();
    let m = part(&scene, "c");
    assert!(MeshInvariants::compute(m).watertight);
    assert_size(m, [0.72, 0.72, 3.0]);
}

#[test]
fn arch_block_is_watertight_and_sized() {
    let scene = build("a = arch(3, 3, 0.6, 0.5)").unwrap();
    let m = part(&scene, "a");
    assert!(MeshInvariants::compute(m).watertight);
    assert_size(m, [3.0, 0.6, 3.0]);
}

#[test]
fn wall_with_door_and_window_is_watertight() {
    let scene = build("w = wall(4, 3, 0.2, openings=[(0, 0, 0.9, 2.1), (1.2, 1.2, 0.6, 0.6)])").unwrap();
    let m = part(&scene, "w");
    assert!(MeshInvariants::compute(m).watertight);
    assert_size(m, [4.0, 0.2, 3.0]);
}

#[test]
fn gable_and_hip_roofs_are_watertight() {
    for style in ["gable", "hip"] {
        let src = format!("r = roof(4, 3, 1.5, style=\"{style}\")");
        let scene = build(&src).unwrap_or_else(|e| panic!("{style} roof failed: {e}"));
        let m = part(&scene, "r");
        assert!(MeshInvariants::compute(m).watertight, "{style} roof not watertight");
        assert_size(m, [4.0, 3.0, 1.5]);
    }
}

#[test]
fn scatter_places_copies_on_the_top_face_deterministically() {
    let src = "ground = box(10, 10, 0.5, z0=-0.5)\nrock = sphere(0.2, segs=8)\nrocks = scatter(rock, on=ground, n=20, seed=3, mask=\"up\", scale_min=0.8, scale_max=1.2)";
    let a = build(src).unwrap();
    let b = build(src).unwrap();
    let ma = part(&a, "rocks");
    assert_eq!(ma.geometry_fingerprint(), part(&b, "rocks").geometry_fingerprint(), "same seed must give the same scatter");
    let (lo, hi) = extent(ma);
    assert!(lo.x >= -5.3 && hi.x <= 5.3 && lo.y >= -5.3 && hi.y <= 5.3, "copies stay on the ground");
    assert!(hi.z < 1.0, "copies sit on the top face, not above it: {hi:?}");
}

#[test]
fn human_is_a_single_watertight_figure_of_the_requested_height() {
    for pose in ["stand", "sit", "t"] {
        let src = format!("h = human(height=1.8, build=\"heavy\", pose=\"{pose}\")");
        let scene = build(&src).unwrap_or_else(|e| panic!("human {pose} failed: {e}"));
        let m = part(&scene, "h");
        assert!(MeshInvariants::compute(m).watertight, "human {pose} not watertight");
        let (lo, hi) = extent(m);
        let height = hi.z - lo.z;
        if pose == "sit" {
            // Seated: the pelvis drops to chair height, so the figure is about three quarters as tall.
            assert!((1.2..1.5).contains(&height), "human sit height {height}");
        } else {
            assert!((height - 1.8).abs() < 0.12, "human {pose} height {height}");
        }
        if pose == "t" {
            assert!(hi.x - lo.x > 1.2, "T pose should have wide arms");
        }
    }
}

#[test]
fn textured_boxes_keep_their_own_textures_in_a_scene_glb() {
    // Two plain boxes with different procedural paint must not be merged into one glTF mesh.
    let src = "a = box(1, 1, 0.1) | paint(expr=\"color = rgb(1, 0, 0)\", res=64)\nb = box(2, 2, 0.2, at=(3, 0, 0)) | paint(expr=\"color = rgb(0, 0, 1)\", res=64)";
    let scene = build(src).expect("scene builds");
    let (a, b) = (std::sync::Arc::clone(scene.get_part("a").unwrap()), std::sync::Arc::clone(scene.get_part("b").unwrap()));
    let nodes = [("a", &a, [0.0; 3]), ("b", &b, [0.0; 3])];
    let glb = viczx_sculpt_core::export::write_scene_glb_bytes(&nodes, true).expect("export");
    let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + len]).unwrap();
    assert_eq!(json["meshes"].as_array().unwrap().len(), 2, "each textured part keeps its own mesh");
    assert_eq!(json["materials"].as_array().unwrap().len(), 2, "each textured part keeps its own material");
}
