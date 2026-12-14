use viczx_sculpt_core::export::write_glb_bytes_with_unit;
use viczx_sculpt_core::primitives::make_cylinder;
use viczx_sculpt_core::rig::{self, RotKey};
use viczx_sculpt_core::Unit;

fn glb_json(bytes: &[u8]) -> serde_json::Value {
    assert_eq!(&bytes[0..4], b"glTF");
    let len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    serde_json::from_slice(&bytes[20..20 + len]).expect("GLB JSON chunk")
}

fn two_bones() -> Vec<rig::BoneSpec> {
    vec![
        ("lower".to_string(), [0.0, 0.0, -1.0], [0.0, 0.0, 0.0], String::new()),
        ("upper".to_string(), [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], "lower".to_string()),
    ]
}

#[test]
fn rigged_cylinder_exports_skin_and_animation_and_poses() {
    // Cylinder spans z in [-1, 1]; "lower" owns the bottom half, "upper" the top half.
    let mut m = make_cylinder(0.5, 2.0, 12, 0);
    rig::rig_mesh(&mut m, &two_bones()).unwrap();
    rig::add_animation(
        &mut m,
        "walk",
        24.0,
        vec![
            RotKey { time: 0.0, bone: 1, rot_deg: [0.0, 0.0, 0.0] },
            RotKey { time: 1.0, bone: 1, rot_deg: [90.0, 0.0, 0.0] },
        ],
    )
    .unwrap();

    let bytes = write_glb_bytes_with_unit(&m, true, Unit::Meter).unwrap();
    let json = glb_json(&bytes);
    assert!(json["skins"].as_array().map_or(false, |a| !a.is_empty()), "skins missing");
    assert!(json["animations"].as_array().map_or(false, |a| !a.is_empty()), "animations missing");
    let text = json.to_string();
    assert!(text.contains("JOINTS_0"));
    assert!(text.contains("WEIGHTS_0"));
    assert!(text.contains("inverseBindMatrices"));

    // Every vertex's weights sum to 1.
    let skel = m.skeleton.as_deref().unwrap();
    assert_eq!(skel.skin.len(), m.verts.len());
    for (_, w) in &skel.skin {
        let s: f32 = w.iter().sum();
        assert!((s - 1.0).abs() < 1e-5, "weights sum to {s}");
    }

    // Posing the upper bone 90 degrees about X moves the top vertices and leaves the bottom ones.
    let before = m.verts.clone();
    let upper = rig::bone_index(&m, "upper").unwrap();
    rig::apply_pose(&mut m, &[(upper, [90.0, 0.0, 0.0])]).unwrap();
    let mut top_moved = 0usize;
    let mut top_total = 0usize;
    for (a, b) in before.iter().zip(m.verts.iter()) {
        let d = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt();
        if a.z > 0.9 {
            top_total += 1;
            if d > 0.5 {
                top_moved += 1;
            }
        } else if a.z < -0.9 {
            // Bottom cap centre belongs wholly to "lower" and must not move. Bottom ring vertices
            // sit 0.5 off the axis, so inverse-square weighting blends in ~17% of "upper": they
            // move much less than the top ring (about 0.24 vs 1.41 here).
            if a.x.hypot(a.y) < 1e-9 {
                assert!(d < 1e-9, "bottom cap centre moved by {d}");
            } else {
                assert!(d < 0.3, "bottom ring moved by {d}");
            }
        }
    }
    assert!(top_total > 0 && top_moved == top_total, "{top_moved}/{top_total} top vertices moved");
    assert!(m.skeleton.is_some(), "pose keeps the skeleton");
}
