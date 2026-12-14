//! `material("preset", ...)` in scripts: presets, overrides, errors, and unchanged `mat(...)` free names.

use viczx_sculpt_core::{Material, Scene};
use viczx_sculpt_lang::{eval_script, Dialect};

fn run(code: &str) -> Scene {
    let mut s = Scene::new();
    if let Err(e) = eval_script(&mut s, Dialect::Pipe, code) {
        panic!("script failed: {e}");
    }
    s
}

fn only_material(s: &Scene, part: &str) -> Material {
    let m = s.get_part(part).expect("part");
    m.materials.iter().find(|x| x.texture.is_none()).cloned().expect("material on part")
}

fn error_of(code: &str) -> String {
    let mut s = Scene::new();
    match eval_script(&mut s, Dialect::Pipe, code) {
        Ok(_) => panic!("expected an error for: {code}"),
        Err(e) => e,
    }
}

#[test]
fn preset_sets_physical_values_and_keeps_colour_argument() {
    let s = run(r#"bottle = box(1,1,2) | material("frosted_plastic", color=(0.2,0.6,0.9))"#);
    let m = only_material(&s, "bottle");
    assert_eq!(m.name, "frosted_plastic");
    assert!((m.color[0] - 0.2).abs() < 1e-5 && (m.color[1] - 0.6).abs() < 1e-5 && (m.color[2] - 0.9).abs() < 1e-5);
    assert!((m.transmission - 0.15).abs() < 1e-5, "preset transmission kept");
    assert!((m.roughness - 0.45).abs() < 1e-5, "preset roughness kept");
}

#[test]
fn overrides_keep_the_other_preset_values() {
    let s = run(r#"shell = box(1,1,1) | material("car_paint", color=(0.7,0,0))"#);
    let m = only_material(&s, "shell");
    assert!((m.color[0] - 0.7).abs() < 1e-5);
    assert!((m.clearcoat - 1.0).abs() < 1e-5, "clearcoat from preset");
    assert!((m.clearcoat_roughness - 0.03).abs() < 1e-5, "clearcoat roughness from preset");
}

#[test]
fn explicit_keywords_override_extensions() {
    let s = run(r#"a = box(1,1,1) | material("car_paint", clearcoat=0.4, sheen=0.5)"#);
    let m = only_material(&s, "a");
    assert!((m.clearcoat - 0.4).abs() < 1e-5);
    assert_eq!(m.sheen_color, [0.5, 0.5, 0.5]);
}

#[test]
fn unknown_preset_lists_names_and_suggests() {
    let err = error_of(r#"a = box(1,1,1) | material("frosted_plastc")"#);
    assert!(err.contains("unknown material preset"), "{err}");
    assert!(err.contains("did you mean 'frosted_plastic'"), "{err}");
    assert!(err.contains("velvet") && err.contains("car_paint"), "list of presets: {err}");
}

#[test]
fn mat_preset_keyword_selects_a_preset() {
    let s = run(r#"a = box(1,1,1) | mat(preset="glass")"#);
    let m = only_material(&s, "a");
    assert_eq!(m.name, "glass");
    assert!((m.transmission - 1.0).abs() < 1e-5);
}

#[test]
fn mat_free_names_are_unchanged() {
    let s = run(r#"a = box(1,1,1) | mat("steel", color=(0.5,0.5,0.5))"#);
    let m = only_material(&s, "a");
    assert_eq!(m.name, "steel");
    assert!((m.color[0] - 0.5).abs() < 1e-5);
    assert!((m.metallic - 0.0).abs() < 1e-6, "free-name default metallic");
    assert!((m.roughness - 0.5).abs() < 1e-6, "free-name default roughness");
    assert_eq!(m.transmission, 0.0);
    assert_eq!(m.clearcoat, 0.0);
    assert_eq!(m.ior, 1.5);
}

#[test]
fn paint_base_takes_the_preset_response_under_the_texture() {
    let s = run(r#"a = box(1,1,1) | paint("wood", base="frosted_plastic")"#);
    let m = s.get_part("a").expect("part");
    let painted = m.materials.iter().find(|x| x.texture.is_some()).expect("painted material");
    assert!((painted.transmission - 0.15).abs() < 1e-5, "transmission from base preset");
}

#[test]
fn paint_base_rejects_unknown_preset() {
    let err = error_of(r#"a = box(1,1,1) | paint("wood", base="plastik")"#);
    assert!(err.contains("unknown material preset"), "{err}");
}

#[test]
fn material_with_its_own_colour_still_accepts_a_free_name() {
    // `material` was an alias of `mat`: old scripts name their own material and give its look
    let mut s = viczx_sculpt_core::Scene::new();
    viczx_sculpt_lang::eval_script(
        &mut s,
        viczx_sculpt_lang::Dialect::Pipe,
        "a = box(1,1,1) | material(\"my_steel\", color=(0.5,0.5,0.55), metallic=0.9)",
    )
    .expect("a free material name with its own colour keeps working");
    let err = viczx_sculpt_lang::eval_script(
        &mut viczx_sculpt_core::Scene::new(),
        viczx_sculpt_lang::Dialect::Pipe,
        "a = box(1,1,1) | material(\"frosted_plastik\")",
    )
    .expect_err("a bare unknown preset is an error");
    assert!(err.contains("did you mean"), "{err}");
}
