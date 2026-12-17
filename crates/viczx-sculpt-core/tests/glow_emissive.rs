//! Glow above 1.0 keeps its brightness: the emissive map is normalised to its peak and the peak is
//! carried as the emissive strength.

use viczx_sculpt_core::mesh::Material;
use viczx_sculpt_core::primitives::make_sphere;
use viczx_sculpt_core::texture;

#[test]
fn bright_glow_is_normalised_into_emissive_strength() {
    let mut tex = texture::preset("noise").expect("preset").0;
    tex.res = 64;
    tex.set_expr("glow = rgb(4, 2, 0)").expect("expression compiles");
    let mut mesh = make_sphere(1.0, 24, 12, 1);
    mesh.materials.push(Material { name: "lava".into(), texture: Some(Box::new(tex)), ..Material::default() });

    let raw = texture::bake_raw(&mesh).expect("bake").expect("textured mesh");
    assert!((raw.emissive_strength - 4.0).abs() < 1e-4, "strength {}", raw.emissive_strength);
    let em = raw.emissive.expect("emissive map");
    let peak = em.iter().copied().max().unwrap_or(0);
    assert!(peak >= 250, "the brightest texel should map to about 1.0 (got {peak})");
}
