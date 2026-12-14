//! GLB camera/light export and texture (UV + base-colour image) round trip.

use viczx_sculpt_core::import::read_glb_parts;
use viczx_sculpt_core::primitives::make_box;
use viczx_sculpt_core::scene::{SceneCamera, SceneLight};
use viczx_sculpt_core::uv::unwrap_lscm;
use viczx_sculpt_core::{Material, PolyMesh, Scene, Unit};

/// Minimal PNG-signature payload; the importer and exporter never decode the image.
fn fake_png() -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    v.extend((0u8..64).map(|i| i.wrapping_mul(7).wrapping_add(3)));
    v
}

/// Parse the JSON chunk of a GLB container.
fn glb_json(glb: &[u8]) -> serde_json::Value {
    assert_eq!(&glb[0..4], b"glTF");
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("GLB JSON chunk")
}

fn textured_box(png: &[u8]) -> PolyMesh {
    let mut mesh = make_box(2.0, 2.0, 2.0, 1);
    unwrap_lscm(&mut mesh, 45.0, 0.01).expect("unwrap box");
    let mat = Material {
        name: "photo".into(),
        image: Some(std::sync::Arc::new(png.to_vec())),
        image_mime: Some("image/png".into()),
        ..Material::default()
    };
    mesh.assign_material(mat, None);
    mesh
}

#[test]
fn camera_and_sun_light_are_exported() {
    let mut scene = Scene::new();
    scene.set_part("block", make_box(2.0, 2.0, 2.0, 1)).expect("part");
    scene.camera = Some(Box::new(SceneCamera { at: [5.0, -8.0, 4.0], look: [0.0, 0.0, 0.0], fov_deg: 50.0 }));
    scene.lights.push(SceneLight {
        kind: "sun".into(),
        at: [3.0, 3.0, 6.0],
        look: [0.0, 0.0, 0.0],
        color: [1.0, 0.95, 0.9],
        intensity: 2.0,
        angle_deg: 45.0,
    });
    let glb = scene.export_scene_glb_bytes(true).expect("scene glb");
    let text = String::from_utf8_lossy(&glb).to_string();
    assert!(text.contains("\"cameras\""), "camera array missing");
    assert!(text.contains("KHR_lights_punctual"), "light extension missing");

    let json = glb_json(&glb);
    let cam = &json["cameras"][0];
    assert_eq!(cam["type"], "perspective");
    let yfov = cam["perspective"]["yfov"].as_f64().unwrap();
    assert!((yfov - 50f64.to_radians()).abs() < 1e-6);
    assert_eq!(json["extensions"]["KHR_lights_punctual"]["lights"][0]["type"], "directional");
    assert!(json["extensionsUsed"].as_array().unwrap().iter().any(|e| e == "KHR_lights_punctual"));
}

#[test]
fn no_camera_or_light_leaves_json_unchanged() {
    let mut scene = Scene::new();
    scene.set_part("block", make_box(2.0, 2.0, 2.0, 1)).expect("part");
    let glb = scene.export_scene_glb_bytes(true).expect("scene glb");
    let json = glb_json(&glb);
    assert!(json.get("cameras").is_none());
    assert!(json.get("extensions").is_none());
}

#[test]
fn uvs_and_image_survive_export_import_export() {
    let png = fake_png();
    let mut scene = Scene::new();
    scene.set_part("photo_box", textured_box(&png)).expect("part");
    scene.set_unit(Unit::Meter);
    let glb1 = scene.export_scene_glb_bytes(true).expect("first export");
    let json1 = glb_json(&glb1);
    assert!(json1["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"].is_object());
    assert_eq!(json1["images"][0]["mimeType"], "image/png");

    let parts = read_glb_parts(&glb1, None).expect("re-import");
    assert_eq!(parts.len(), 1);
    let (_, imported) = &parts[0];
    assert!(imported.faces.iter().all(|f| f.uvs.len() == 3), "UVs lost on import");
    let img = imported
        .materials
        .iter()
        .find_map(|m| m.image.clone())
        .expect("image material imported");
    assert_eq!(img.as_slice(), png.as_slice(), "image bytes changed");

    let mut scene2 = Scene::new();
    scene2.set_part("photo_box", imported.clone()).expect("part 2");
    let glb2 = scene2.export_scene_glb_bytes(true).expect("second export");
    let json2 = glb_json(&glb2);
    assert!(json2["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_number());
    assert!(json2["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"].is_object());
    let blen = json2["bufferViews"][json2["images"][0]["bufferView"].as_u64().unwrap() as usize]["byteLength"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(blen, png.len());
}
