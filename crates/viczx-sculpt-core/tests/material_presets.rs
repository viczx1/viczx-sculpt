//! Physical material presets: every preset exports a valid GLB and writes the glTF
//! extensions that match its physical response. Default materials write no extensions.

use viczx_sculpt_core::materials::{preset, preset_names, suggest};
use viczx_sculpt_core::primitives::make_box;
use viczx_sculpt_core::{Material, Scene};

/// Parse the JSON chunk of a GLB container.
fn glb_json(glb: &[u8]) -> serde_json::Value {
    assert_eq!(&glb[0..4], b"glTF");
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("GLB JSON chunk")
}

/// Export a unit box carrying `mat` as a scene GLB and return its JSON chunk.
fn export_with(mat: Material) -> serde_json::Value {
    let mut mesh = make_box(1.0, 1.0, 1.0, 1);
    mesh.assign_material(mat, None);
    let mut scene = Scene::new();
    scene.set_part("part", mesh).expect("part");
    let glb = scene.export_scene_glb_bytes(true).expect("scene glb");
    glb_json(&glb)
}

fn used_extensions(json: &serde_json::Value) -> Vec<String> {
    json["extensionsUsed"]
        .as_array()
        .map(|a| a.iter().filter_map(|e| e.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

fn first_material(json: &serde_json::Value) -> &serde_json::Value {
    &json["materials"][0]
}

#[test]
fn every_preset_exports_a_valid_glb() {
    for name in preset_names() {
        let mat = preset(name).expect("listed preset resolves");
        let json = export_with(mat);
        assert_eq!(json["asset"]["version"], "2.0", "{name}");
        assert_eq!(first_material(&json)["name"], name, "{name}");
        assert!(first_material(&json)["pbrMetallicRoughness"]["baseColorFactor"].is_array(), "{name}");
    }
}

#[test]
fn glass_writes_transmission_and_volume() {
    let json = export_with(preset("glass").expect("glass"));
    let used = used_extensions(&json);
    assert!(used.iter().any(|e| e == "KHR_materials_transmission"), "{used:?}");
    assert!(used.iter().any(|e| e == "KHR_materials_volume"), "{used:?}");
    assert!(used.iter().any(|e| e == "KHR_materials_ior"), "{used:?}");
    let ext = &first_material(&json)["extensions"];
    assert!(ext["KHR_materials_volume"]["thicknessFactor"].as_f64().unwrap_or(0.0) > 0.0);
    assert!(ext["KHR_materials_volume"]["attenuationDistance"].as_f64().is_some());
}

#[test]
fn car_paint_writes_clearcoat() {
    let json = export_with(preset("car_paint").expect("car_paint"));
    assert!(used_extensions(&json).iter().any(|e| e == "KHR_materials_clearcoat"));
    let cc = &first_material(&json)["extensions"]["KHR_materials_clearcoat"];
    assert!((cc["clearcoatFactor"].as_f64().unwrap_or(0.0) - 1.0).abs() < 1e-6);
    assert!((cc["clearcoatRoughnessFactor"].as_f64().unwrap_or(0.0) - 0.03).abs() < 1e-4);
}

#[test]
fn velvet_writes_sheen_and_brushed_steel_writes_anisotropy() {
    let velvet = export_with(preset("velvet").expect("velvet"));
    assert!(used_extensions(&velvet).iter().any(|e| e == "KHR_materials_sheen"));
    let steel = export_with(preset("brushed_steel").expect("brushed_steel"));
    assert!(used_extensions(&steel).iter().any(|e| e == "KHR_materials_anisotropy"));
}

#[test]
fn default_material_writes_no_physical_extensions() {
    let json = export_with(Material::default());
    assert!(used_extensions(&json).is_empty(), "{:?}", used_extensions(&json));
    assert!(first_material(&json).get("extensions").is_none());
    assert!(first_material(&json).get("alphaMode").is_none());
}

#[test]
fn unused_extension_fields_keep_default_output() {
    let plain = export_with(Material { name: "steel".into(), metallic: 1.0, roughness: 0.3, ..Material::default() });
    assert!(used_extensions(&plain).is_empty());
    assert!(first_material(&plain).get("extensions").is_none());
}

#[test]
fn preset_names_suggest_close_matches() {
    assert_eq!(suggest("gloss_plastic"), Some("glossy_plastic"));
    assert!(preset("not_a_material").is_none());
}
