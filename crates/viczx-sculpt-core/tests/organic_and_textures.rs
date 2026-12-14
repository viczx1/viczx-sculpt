//! viczx-sculpt additions: distance-field blending and baked procedural textures.

use viczx_sculpt_core::blend::{blend, Shape};
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::primitives::{make_box, make_cylinder, make_sphere};
use viczx_sculpt_core::{texture, Material, MeshInvariants};

#[test]
fn overlapping_shapes_blend_into_one_watertight_skin() {
    let a = make_box(1.0, 1.0, 0.4, 1);
    let b = make_sphere(0.4, 24, 16, 2);
    let hole = make_cylinder(0.15, 2.0, 24, 3);
    let m = blend(&[Shape::Mesh(&a), Shape::Mesh(&b)], &[Shape::Mesh(&hole)], 0.15, 48, 4).unwrap();
    let inv = MeshInvariants::compute(&m);
    assert!(inv.watertight && inv.non_manifold_edges == 0 && inv.consistent_winding);
    assert_eq!(inv.genus, 1, "the cut leaves one through-hole");
}

#[test]
fn a_limb_chain_is_closed_and_spans_its_radii() {
    let chain = [(Vec3::ZERO, 0.3), (Vec3::new(1.0, 0.0, 0.0), 0.1)];
    let m = blend(&[Shape::Limb(&chain)], &[], 0.0, 64, 1).unwrap();
    assert!(MeshInvariants::compute(&m).watertight);
    let bb = m.aabb();
    assert!((bb.min.x + 0.3).abs() < 0.03 && (bb.max.x - 1.1).abs() < 0.03);
}

#[test]
fn every_preset_bakes_into_an_embedded_glb_texture() {
    for name in texture::PRESET_NAMES.split(", ") {
        let (mut tex, roughness, metallic) = texture::preset(name).unwrap_or_else(|| panic!("missing preset {name}"));
        tex.res = 64;
        let mut m = make_box(1.0, 1.0, 1.0, 1);
        m.assign_material(
            Material { name: name.into(), roughness, metallic, texture: Some(Box::new(tex)), ..Material::default() },
            None,
        );
        let glb = viczx_sculpt_core::export::write_glb_bytes(&m, true).unwrap();
        let text = String::from_utf8_lossy(&glb);
        assert!(text.contains("\"baseColorTexture\"") && text.contains("\"normalTexture\""), "{name}");
    }
}
