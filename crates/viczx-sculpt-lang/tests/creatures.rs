//! `creature(...)` and `fur(...)`: every species and coat builds strictly and watertight, the face
//! carries its own materials, size scales the animal, unknown names are reported, and fur is an
//! open part that keeps off the eyes and nose.
use viczx_sculpt_core::invariants::MeshInvariants;
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::{PolyMesh, Scene};
use viczx_sculpt_lang::{eval_script, Dialect};

/// Species and coat pairs that must build; every coat of both families is covered.
const SPECIES_COATS: &[(&str, &str)] = &[
    ("cat", "orange_tabby"),
    ("cat", "grey_tabby"),
    ("cat", "black"),
    ("cat", "white"),
    ("cat", "tuxedo"),
    ("cat", "calico"),
    ("cat", "siamese"),
    ("kitten", "tuxedo"),
    ("dog", "golden"),
    ("dog", "black"),
    ("dog", "brown"),
    ("dog", "dalmatian"),
    ("dog", "husky"),
    ("puppy", "dalmatian"),
];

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

#[test]
fn every_species_and_coat_builds_strict_and_watertight() {
    for (species, coat) in SPECIES_COATS {
        let src = format!("c = creature(\"{species}\", coat=\"{coat}\")");
        let scene = build(&src).unwrap_or_else(|e| panic!("{species}/{coat} failed: {e}"));
        let m = part(&scene, "c");
        assert!(!m.faces.is_empty(), "{species}/{coat} has no faces");
        assert!(MeshInvariants::compute(m).watertight, "{species}/{coat} is not watertight");
    }
}

#[test]
fn default_creature_is_a_cat_with_its_face_materials() {
    let scene = build("c = creature(\"cat\")").expect("default cat builds");
    let m = part(&scene, "c");
    for name in ["cat_orange_tabby", "cat_eye", "cat_pupil", "cat_nose"] {
        assert!(m.materials.iter().any(|x| x.name == name), "missing material {name}");
    }
    let tex = m.materials.iter().find(|x| x.name == "cat_orange_tabby").and_then(|x| x.texture.as_ref());
    assert!(tex.is_some(), "the coat carries its 3D texture");
}

#[test]
fn dog_has_its_own_face_materials() {
    let scene = build("d = creature(\"dog\", coat=\"husky\")").expect("dog builds");
    let m = part(&scene, "d");
    for name in ["dog_eye", "dog_pupil", "dog_nose"] {
        assert!(m.materials.iter().any(|x| x.name == name), "missing material {name}");
    }
}

#[test]
fn size_scales_the_bounding_box() {
    let small = build("c = creature(\"cat\", size=1)").expect("size 1 builds");
    let big = build("c = creature(\"cat\", size=2)").expect("size 2 builds");
    let (lo1, hi1) = extent(part(&small, "c"));
    let (lo2, hi2) = extent(part(&big, "c"));
    let (s1, s2) = (hi1 - lo1, hi2 - lo2);
    for (a, b) in [(s1.x, s2.x), (s1.y, s2.y), (s1.z, s2.z)] {
        let ratio = b / a;
        assert!((1.9..=2.1).contains(&ratio), "axis ratio {ratio} is not close to 2");
    }
}

#[test]
fn unknown_species_lists_the_valid_ones() {
    match build("c = creature(\"wolf\")") {
        Ok(_) => panic!("wolf should not be a species"),
        Err(e) => assert!(e.contains("cat, kitten, dog, puppy"), "message was: {e}"),
    }
}

#[test]
fn unknown_coat_lists_the_coats_for_that_species() {
    match build("c = creature(\"dog\", coat=\"tabby\")") {
        Ok(_) => panic!("tabby is not a dog coat"),
        Err(e) => assert!(e.contains("golden, black, brown, dalmatian, husky"), "message was: {e}"),
    }
}

#[test]
fn fur_is_an_open_part_with_the_requested_tufts_and_none_on_the_face() {
    let src = "c = creature(\"cat\", coat=\"grey_tabby\")\nc_fur = c | fur(length=0.016, count=2000, seed=7)";
    let scene = build(src).expect("fur builds");
    let fur = part(&scene, "c_fur");
    assert!(fur.open_surface, "fur is an open surface");
    assert_eq!(fur.faces.len(), 3 * 2000, "three faces per tuft (a bent blade: root plus lighter tip)");

    let body = part(&scene, "c");
    let face_points: Vec<Vec3> = body
        .faces
        .iter()
        .filter(|f| {
            body.materials.get(f.mat_id as usize).is_some_and(|m| {
                ["_eye", "_pupil", "_nose", "_glint"].iter().any(|s| m.name.ends_with(s))
            })
        })
        .flat_map(|f| f.verts.iter().map(|&v| body.verts[v]))
        .collect();
    assert!(!face_points.is_empty(), "the face has eye and nose materials");
    // vertices come in (root, root, middle, tip) quadruples: only the two roots sit on the skin
    for (i, &root) in fur.verts.iter().enumerate() {
        if i % 4 >= 2 {
            continue;
        }
        for &q in &face_points {
            assert!((root - q).len() >= 0.02, "a tuft root sits on the face at {root:?}");
        }
    }
}
