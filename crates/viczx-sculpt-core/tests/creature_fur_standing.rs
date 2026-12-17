//! Fur tufts shade like their skin and avoid excluded zones; the standing creature pose.

use viczx_sculpt_core::creature::{creature, fur, CreatureSpec};
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::primitives::make_box;

fn spec<'a>(species: &'a str, pose: &'a str) -> CreatureSpec<'a> {
    CreatureSpec { species, pose, size: 1.0, coat: None, colors: Vec::new(), seed: 0, tris: None, rig: false }
}

#[test]
fn fur_tufts_carry_the_skin_normal_and_a_lighter_tip_material() {
    let skin = make_box(1.0, 1.0, 1.0, 1);
    let tufts = fur(&skin, 0.05, 300, 7, &[], 2).expect("fur");
    assert_eq!(tufts.shading_normals.len(), tufts.verts.len());

    // Every tuft corner shades with a unit skin normal, not the tuft triangle's own normal.
    let (flat, offsets) = tufts.compute_corner_normals_flat();
    let mut checked = 0usize;
    for (fi, face) in tufts.faces.iter().enumerate() {
        for (ci, &v) in face.verts.iter().enumerate() {
            if let Some(n) = tufts.shading_normals[v] {
                let got = flat[offsets[fi] + ci];
                assert!((got - n.normalized()).len() < 1e-9, "corner normal {got:?} != skin normal {n:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "no tuft corners were checked");

    // The upper blade uses a lighter twin of the skin material.
    let tip = tufts.materials.iter().find(|m| m.name.ends_with("_tip")).expect("tip material");
    let base = tufts.materials.iter().find(|m| !m.name.ends_with("_tip")).expect("skin material");
    assert!(tip.color[0] >= base.color[0] && tip.color[1] >= base.color[1] && tip.color[2] >= base.color[2]);
    assert!(tip.color[..3].iter().zip(&base.color[..3]).any(|(t, b)| t > b), "tip colour should be lighter");
}

#[test]
fn excluded_zones_keep_tuft_tips_out_not_only_roots() {
    // Tuft vertices come four at a time (root A, root B, middle, tip), so every fourth one from 3 is a tip.
    let skin = make_box(1.0, 1.0, 1.0, 1);
    let centre = Vec3::new(0.0, 0.0, 0.5);
    let radius = 0.25;
    let tufts = fur(&skin, 0.05, 300, 7, &[(centre, radius)], 2).expect("fur");
    assert_eq!(tufts.verts.len(), 4 * 300);
    for tip in tufts.verts.iter().skip(3).step_by(4) {
        let gap = (*tip - centre).len();
        assert!(gap >= radius - 1e-9, "a tuft tip ends {gap} from the excluded centre");
    }
}

#[test]
fn standing_pose_has_a_horizontal_body_and_sitting_stays_upright() {
    let extent = |pose: &str| {
        let m = creature(&spec("cat", pose), 1).expect("creature builds");
        let bb = m.aabb();
        let d = bb.max - bb.min;
        (d.y, d.z)
    };
    let (length_standing, height_standing) = extent("standing");
    let (_, height_sitting) = extent("sitting");
    assert!(length_standing > height_standing, "standing cat: length {length_standing} height {height_standing}");
    assert!(height_sitting > extent("sitting").0, "sitting cat should stay upright");
    assert!(creature(&spec("puppy", "standing"), 1).is_ok());
    assert!(creature(&spec("dog", "standing"), 1).is_ok());
    let err = creature(&spec("cat", "flying"), 1).expect_err("unknown pose");
    assert!(err.contains("standing"), "{err}");
}
