//! `--glb-quantize`: scene GLBs store int16 positions and int8 normals, and the instance nodes carry
//! the dequantisation, so the decoded world positions match the float export.

use std::sync::Arc;

use viczx_sculpt_core::export::write_scene_glb_bytes_with_options;
use viczx_sculpt_core::instancing::{GlbSceneOptions, SceneExportNode, Trs};
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::primitives::make_box;
use viczx_sculpt_core::units::Unit;

/// Splits a binary glTF into its JSON document and its BIN chunk.
fn split_glb(bytes: &[u8]) -> (serde_json::Value, &[u8]) {
    let jlen = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + jlen]).expect("glTF JSON");
    let bin_start = 20 + jlen + 8;
    (json, &bytes[bin_start..])
}

/// World positions of the first primitive of the first mesh node: the node transform applied to the
/// stored positions (float or normalised int16).
fn world_positions(bytes: &[u8]) -> Vec<[f64; 3]> {
    let (json, bin) = split_glb(bytes);
    let node = json["nodes"]
        .as_array()
        .and_then(|ns| ns.iter().find(|n| n.get("mesh").is_some()))
        .expect("a mesh node");
    let vec3 = |v: &serde_json::Value, d: [f64; 3]| -> [f64; 3] {
        v.as_array().map_or(d, |a| [0, 1, 2].map(|i| a[i].as_f64().unwrap_or(d[i])))
    };
    let t = vec3(&node["translation"], [0.0; 3]);
    let s = vec3(&node["scale"], [1.0; 3]);
    let mesh_index = node["mesh"].as_u64().expect("mesh index") as usize;
    let prim = &json["meshes"][mesh_index]["primitives"][0];
    let acc = &json["accessors"][prim["attributes"]["POSITION"].as_u64().expect("POSITION") as usize];
    let view = &json["bufferViews"][acc["bufferView"].as_u64().expect("view") as usize];
    let count = acc["count"].as_u64().expect("count") as usize;
    let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let stride = view["byteStride"].as_u64().map_or(
        if acc["componentType"] == 5122 { 6 } else { 12 },
        |v| v as usize,
    );
    (0..count)
        .map(|i| {
            let at = offset + i * stride;
            let mut p = [0.0; 3];
            for (a, slot) in p.iter_mut().enumerate() {
                *slot = if acc["componentType"] == 5122 {
                    let raw = i16::from_le_bytes([bin[at + 2 * a], bin[at + 2 * a + 1]]);
                    f64::from(raw) / 32767.0
                } else {
                    let raw = [bin[at + 4 * a], bin[at + 4 * a + 1], bin[at + 4 * a + 2], bin[at + 4 * a + 3]];
                    f64::from(f32::from_le_bytes(raw))
                };
            }
            [0, 1, 2].map(|a| t[a] + s[a] * p[a])
        })
        .collect()
}

fn export(mesh: &Arc<viczx_sculpt_core::mesh::PolyMesh>, quantize: bool) -> Vec<u8> {
    let node = SceneExportNode {
        name: "box",
        group: None,
        mesh,
        trs: Trs::from_translation(Vec3::new(3.0, -2.0, 0.5)),
    };
    let opts = GlbSceneOptions { quantize, ..Default::default() };
    write_scene_glb_bytes_with_options(&[node], Unit::Millimeter, opts).expect("scene glb")
}

#[test]
fn quantized_scene_glb_is_smaller_and_decodes_to_the_same_positions() {
    let mesh = Arc::new(make_box(2.0, 1.0, 0.5, 1));
    let float_glb = export(&mesh, false);
    let quant_glb = export(&mesh, true);

    let (json, _) = split_glb(&quant_glb);
    let used: Vec<&str> = json["extensionsUsed"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    assert!(used.contains(&"KHR_mesh_quantization"), "extensionsUsed was {used:?}");
    assert!(quant_glb.len() < float_glb.len(), "quantized {} >= float {}", quant_glb.len(), float_glb.len());

    let float_pts = world_positions(&float_glb);
    let quant_pts = world_positions(&quant_glb);
    assert_eq!(float_pts.len(), quant_pts.len());
    // 1/32767 of the half-size is the resolution: well under a micron-scale tolerance here.
    for (a, b) in float_pts.iter().zip(&quant_pts) {
        for k in 0..3 {
            assert!((a[k] - b[k]).abs() < 1e-3, "float {a:?} vs quantized {b:?}");
        }
    }
}
