//! Texture expressions: compile errors, baked output, fallbacks, determinism and serialisation.

use std::time::Instant;

use viczx_sculpt_core::primitives::make_sphere;
use viczx_sculpt_core::texexpr;
use viczx_sculpt_core::texture::{self, Texture};
use viczx_sculpt_core::{Material, PolyMesh};

/// The four recipes from SKILL.md, as written in examples/texture_expressions.sculta.
const RECIPES: [&str; 4] = [
    "v = fbm(p*3, 5); veins = pow(1 - abs(sin((p.x + 3*v)*4)), 3); color = mix(rgb(0.92,0.91,0.88), rgb(0.25,0.28,0.35), veins); rough = 0.15 + 0.2*v; height = veins*0.002",
    "s = hexgrid(p*7); tone = fbm(p*4, 3); color = mix(hex('#3d5a2a'), hex('#8fa860'), tone) * (0.55 + 0.45*s); rough = 0.45; height = smoothstep(0, 0.4, s)*0.01",
    "c = smoothstep(0.56, 0.58, fbm(p*10, 5) + 0.15*fbm(p*30, 2)); rust = fbm(p*5, 4); steel = mix(rgb(0.45,0.22,0.1), rgb(0.62,0.4,0.22), rust); red = mix(rgb(0.7,0.08,0.06), rgb(0.5,0.04,0.03), fbm(p*12, 3)); color = mix(red, steel, c); metal = c; rough = mix(0.35, 0.8, c); height = c*0.003",
    "k = cells2(p*4 + fbm(p*2, 3)*0.6); crack = 1 - smoothstep(0, 0.12, k); color = mix(rgb(0.12,0.1,0.09), rgb(0.22,0.18,0.16), cellid(p*4)); glow = crack*rgb(1, 0.45, 0.08)*2.5; rough = 0.85; height = (1 - crack)*0.004",
];

fn sphere_with(tex: Texture) -> PolyMesh {
    let mut mesh = make_sphere(1.0, 48, 24, 1);
    mesh.materials.push(Material { name: "expr".into(), texture: Some(Box::new(tex)), ..Material::default() });
    mesh
}

/// A texture whose only colour is `colors[0]`, with the given expression on top.
fn expr_texture(src: &str, res: u32) -> Texture {
    let mut tex = texture::preset("noise").expect("test setup").0;
    tex.pattern = texture::Pattern::Solid;
    tex.colors = vec![[0.0, 1.0, 0.0]];
    tex.res = res;
    tex.set_expr(src).expect("expression compiles");
    tex
}

#[test]
fn parse_errors_name_the_column_and_suggest_a_fix() {
    let err = texexpr::compile("color = nosie(p)").unwrap_err();
    assert_eq!(err, "texture expr: unknown function 'nosie' at column 9 (did you mean 'noise'?)");

    let err = texexpr::compile("veins = 1; color = rgb(veins, 0, 0) + veinz").unwrap_err();
    assert!(err.contains("unknown name 'veinz' at column"), "{err}");
    assert!(err.contains("did you mean 'veins'?"), "{err}");

    let err = texexpr::compile("color = rgb(1, 0, 0)\ncolor = mix(p, 1)").unwrap_err();
    assert!(err.contains("line 2"), "{err}");
    assert!(err.contains("mix() takes 3 arguments, got 2"), "{err}");
}

#[test]
fn constant_expression_bakes_pure_red() {
    let mesh = sphere_with(expr_texture("color = rgb(1, 0, 0)", 128));
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("textured");
    let lit: Vec<&[u8]> = raw.base.chunks_exact(3).filter(|p| p.iter().any(|&c| c != 0)).collect();
    assert!(lit.len() > 1000, "the sphere should cover many texels (got {})", lit.len());
    assert!(lit.iter().all(|p| **p == [255, 0, 0]), "every painted texel should be pure red");
    assert!(raw.emissive.is_none(), "no glow output means no emissive map");
}

#[test]
fn unset_outputs_fall_back_to_the_base_texture() {
    // Only roughness is set: the colour stays the base's solid green, metalness stays 0.
    let mesh = sphere_with(expr_texture("rough = 0.9", 128));
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("textured");
    let painted = raw.base.chunks_exact(3).filter(|p| p.iter().any(|&c| c != 0)).count();
    assert!(painted > 1000);
    assert!(raw.base.chunks_exact(3).all(|p| p == [0, 0, 0] || p == [0, 255, 0]), "colour should be the base green");
    let rough_px: Vec<u8> = raw.rough_metal.chunks_exact(3).filter(|p| p[1] != 0).map(|p| p[1]).collect();
    assert!(!rough_px.is_empty());
    assert!(rough_px.iter().all(|&g| (229..=231).contains(&g)), "roughness should be 0.9 everywhere");
    assert!(raw.rough_metal.chunks_exact(3).all(|p| p[2] == 0), "metalness should stay at the material's 0");
}

#[test]
fn bakes_are_byte_identical_between_runs() {
    let mesh = sphere_with(expr_texture(RECIPES[2], 128));
    let a = texture::bake_raw(&mesh).expect("test setup").expect("test setup");
    let b = texture::bake_raw(&mesh).expect("test setup").expect("test setup");
    assert_eq!(a.base, b.base);
    assert_eq!(a.rough_metal, b.rough_metal);
    assert_eq!(a.normal, b.normal);
}

#[test]
fn texture_with_expression_round_trips_through_serde() {
    let tex = expr_texture(RECIPES[3], 256);
    let json = serde_json::to_string(&tex).expect("test setup");
    assert!(json.contains("\"expr\""), "{json}");
    let back: Texture = serde_json::from_str(&json).expect("test setup");
    assert_eq!(back, tex);
    assert_eq!(back.expr.as_deref(), Some(RECIPES[3]));

    // a texture without an expression keeps its old shape
    let plain = texture::preset("marble").expect("test setup").0;
    assert!(!serde_json::to_string(&plain).expect("test setup").contains("\"expr\""));
}

#[test]
fn the_four_recipes_compile_and_drive_their_outputs() {
    for (i, src) in RECIPES.iter().enumerate() {
        let prog = texexpr::compile(src).unwrap_or_else(|e| panic!("recipe {i}: {e}"));
        assert!(prog.writes_glow() == (i == 3), "only the lava recipe emits light");
    }
}

#[test]
fn glow_writes_an_emissive_map() {
    let mesh = sphere_with(expr_texture(RECIPES[3], 128));
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("test setup");
    let em = raw.emissive.as_ref().expect("lava glows");
    assert!(em.chunks_exact(3).any(|p| p[0] > 200 && p[1] > 50), "cracks should emit orange-yellow");
    let baked = texture::bake(&mesh).expect("test setup").expect("test setup");
    assert!(baked.emissive.as_ref().is_some_and(|p| p.starts_with(&[0x89, b'P', b'N', b'G'])));
}

#[test]
fn bake_1024_recipe_timing() {
    let mut stone = texture::preset("stone").expect("test setup").0;
    stone.res = 1024;
    let t = Instant::now();
    let _ = texture::bake_raw(&sphere_with(stone)).expect("test setup").expect("test setup");
    eprintln!("baseline preset bake: {:.2}s", t.elapsed().as_secs_f64());
    let mesh = sphere_with(expr_texture(RECIPES[2], 1024));
    let t = Instant::now();
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("test setup");
    let secs = t.elapsed().as_secs_f64();
    eprintln!("1024px chipped-paint bake: {secs:.2}s ({} bytes)", raw.base.len());
    assert_eq!(raw.res, 1024);
}
