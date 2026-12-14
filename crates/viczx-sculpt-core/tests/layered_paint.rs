//! Layered texture painting: masks, layer blending, curvature masks, and baked output.

use viczx_sculpt_core::blend::{blend, Shape};
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::primitives::{make_box, make_cylinder, make_sphere};
use viczx_sculpt_core::texture::{self, Layer, Mask, Pattern, Texture};
use viczx_sculpt_core::{Material, PolyMesh};

fn solid(color: [f32; 3]) -> Texture {
    let (mut t, _, _) = texture::preset("noise").expect("noise preset exists");
    t.pattern = Pattern::Solid;
    t.colors = vec![color];
    t.res = 128;
    t
}

fn layer(tex: Texture, masks: Vec<Mask>) -> Layer {
    Layer { tex, opacity: 1.0, roughness: None, metallic: None, masks, soft: 0.05, invert: false, projection: None }
}

/// Mean per-vertex normal, from the faces around each vertex.
fn vertex_normals(m: &PolyMesh) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; m.verts.len()];
    for (fi, f) in m.faces.iter().enumerate() {
        let n = m.face_normal(fi);
        for &v in &f.verts {
            acc[v] += n;
        }
    }
    acc.into_iter().map(|n| if n.len_sq() > 0.0 { n.normalized() } else { Vec3::new(0.0, 0.0, 1.0) }).collect()
}

#[test]
fn noise_base_with_white_top_layer_bakes_bright_and_dark_pixels() {
    let mut base = texture::preset("noise").expect("test setup").0;
    base.res = 128;
    base.layers.push(layer(solid([1.0, 1.0, 1.0]), vec![Mask::Up]));
    let mut mesh = make_sphere(1.0, 32, 16, 1);
    mesh.materials.push(Material { name: "fur".into(), texture: Some(Box::new(base)), ..Material::default() });

    let raw = texture::bake_raw(&mesh).expect("test setup").expect("textured mesh bakes");
    let reds: Vec<u8> = raw.base.chunks_exact(3).map(|p| p[0]).collect();
    let bright = reds.iter().filter(|&&r| r >= 240).count();
    let dark = reds.iter().filter(|&&r| r <= 90).count();
    assert!(bright > 100, "the white layer should cover visible texels (got {bright})");
    assert!(dark > 100, "the noise base should keep dark texels (got {dark})");

    // the same mesh still exports as a GLB-ready PNG set
    let baked = texture::bake(&mesh).expect("test setup").expect("bake");
    assert!(baked.base_color.starts_with(&[0x89, b'P', b'N', b'G']));
}

#[test]
fn cavity_mask_is_higher_inside_a_hole_than_on_a_flat_face() {
    // A plate with a through-hole: the hole wall is concave, the top face is flat.
    let plate = make_box(1.0, 1.0, 0.4, 1);
    let hole = make_cylinder(0.15, 2.0, 24, 3);
    let m = blend(&[Shape::Mesh(&plate)], &[Shape::Mesh(&hole)], 0.0, 48, 4).expect("test setup");
    let curv = texture::vertex_curvature(&m);
    let normals = vertex_normals(&m);

    let (mut wall, mut flat) = (Vec::new(), Vec::new());
    for (v, p) in m.verts.iter().enumerate() {
        let r = (p.x * p.x + p.y * p.y).sqrt();
        if (r - 0.15).abs() < 0.02 && p.z.abs() < 0.21 {
            wall.push(Mask::Cavity.eval(*p, normals[v], curv[v], 0.05));
        }
        if (p.z - 0.2).abs() < 1e-6 && r > 0.4 {
            flat.push(Mask::Cavity.eval(*p, normals[v], curv[v], 0.05));
        }
    }
    assert!(!wall.is_empty() && !flat.is_empty(), "both regions should have vertices");
    let mean = |xs: &[f64]| xs.iter().sum::<f64>() / xs.len() as f64;
    let (wm, fm) = (mean(&wall), mean(&flat));
    assert!(wm > fm + 0.3, "cavity inside the hole ({wm:.3}) should exceed the flat face ({fm:.3})");
    assert!(fm < 0.05, "a flat face should not read as cavity ({fm:.3})");
}

#[test]
fn layered_texture_round_trips_through_serde() {
    let mut base = texture::preset("wood").expect("test setup").0;
    base.layers.push(Layer {
        roughness: Some(0.8),
        metallic: Some(0.1),
        invert: true,
        ..layer(solid([0.9, 0.5, 0.2]), vec![Mask::Dir([0.0, 0.0, 1.0]), Mask::Height(-1.0, 0.5), Mask::Boxed([-1.0; 3], [1.0; 3]), Mask::Noise(0.3), Mask::Sphere([0.0; 3], 0.5)])
    });
    let json = serde_json::to_string(&base).expect("test setup");
    let back: Texture = serde_json::from_str(&json).expect("test setup");
    assert_eq!(back, base);
    assert_eq!(back.layers.len(), 1);

    // plain textures without a `layers` key still load, with no layers
    let mut plain = serde_json::to_value(texture::preset("wood").expect("test setup").0).expect("test setup");
    plain.as_object_mut().expect("test setup").remove("layers");
    let old: Texture = serde_json::from_value(plain).expect("test setup");
    assert!(old.layers.is_empty());
}
