//! Self-critique hints (`BLOCKOUT`, `UNTEXTURED`, `FLOATING`, `SINKING`, `FACELESS`, `TINY`):
//! each triggers on its minimal bad case, stays quiet on a good case, and is silenced by `allow()`.

use viczx_sculpt_core::{LintOptions, Scene};
use viczx_sculpt_lang::{eval_script, Dialect};

/// `CODE:part` for every HINT finding the lint reports for `code`.
fn hints(code: &str) -> Vec<String> {
    let mut scene = Scene::new();
    let obs = eval_script(&mut scene, Dialect::Pipe, code).expect("script failed");
    assert!(obs.ok, "script not ok:\n{}", obs.text);
    scene
        .lint(LintOptions::default())
        .findings
        .iter()
        .filter(|f| f.severity.as_str() == "HINT")
        .map(|f| format!("{}:{}", f.code, f.part))
        .collect()
}

fn has(found: &[String], code: &str, part: &str) -> bool {
    found.iter().any(|h| h == &format!("{code}:{part}"))
}

fn has_code(found: &[String], code: &str) -> bool {
    found.iter().any(|h| h.starts_with(&format!("{code}:")))
}

const GLUED_CAT: &str = "cat = sphere(0.7) | add(sphere(0.5) | move(0, 0, 1.2)) | add(sphere(0.2) | move(-0.3, 0, 1.8)) \
    | add(sphere(0.2) | move(0.3, 0, 1.8)) | add(sphere(0.3) | move(-0.4, -0.4, 0.1)) \
    | add(sphere(0.3) | move(0.4, -0.4, 0.1)) | add(cone(0.1, 0.3, 0.9) | move(0.8, 0.3, 0.4)) \
    | add(cone(0.1, 0.3, 0.9) | move(0, 0.6, 0.3))";

#[test]
fn blockout_triggers_on_spheres_glued_with_add() {
    let found = hints(GLUED_CAT);
    assert!(has(&found, "BLOCKOUT", "cat"), "expected BLOCKOUT on glued cat, got {found:?}");
}

#[test]
fn blockout_triggers_on_scene_of_separate_spheres() {
    let code = "head = sphere(0.5) | move(0, 0, 1.2)\n\
                body = sphere(0.7) | move(0, 0, 0.6)\n\
                ear1 = sphere(0.2) | move(-0.3, 0, 1.8)\n\
                ear2 = sphere(0.2) | move(0.3, 0, 1.8)\n\
                leg1 = sphere(0.3) | move(-0.4, -0.4, 0.1)\n\
                leg2 = sphere(0.3) | move(0.4, -0.4, 0.1)";
    let found = hints(code);
    assert!(has(&found, "BLOCKOUT", "scene"), "expected scene BLOCKOUT, got {found:?}");
}

#[test]
fn blockout_quiet_on_boxes_used_on_purpose() {
    let code = "b1 = box(1, 1, 1, z0=0)\n\
                b2 = box(1, 1, 1, z0=0) | move(1, 0, 0)\n\
                b3 = box(1, 1, 1, z0=0) | move(2, 0, 0)\n\
                b4 = box(1, 1, 1, z0=0) | move(3, 0, 0)\n\
                b5 = box(1, 1, 1, z0=0) | move(4, 0, 0)\n\
                b6 = box(1, 1, 1, z0=0) | move(5, 0, 0)";
    assert!(!has_code(&hints(code), "BLOCKOUT"));
}

#[test]
fn creature_triggers_no_hints() {
    let found = hints("cat = creature(\"cat\")");
    assert!(found.is_empty(), "creature(\"cat\") must trigger nothing, got {found:?}");
}

#[test]
fn floating_triggers_above_ground_and_not_when_touching() {
    let bad = "ground = box(10, 10, 0.2, z0=0)\nblock = box(1, 1, 1, z0=1.2)";
    let found = hints(bad);
    assert!(has(&found, "FLOATING", "block"), "expected FLOATING, got {found:?}");

    let good = "ground = box(10, 10, 0.2, z0=0)\nblock = box(1, 1, 1, z0=0.2)";
    assert!(!has_code(&hints(good), "FLOATING"));
}

#[test]
fn sinking_triggers_when_mostly_inside_another_part() {
    let bad = "big = box(4, 4, 4, z0=0)\nsmall = box(1, 1, 1, z0=1)";
    let found = hints(bad);
    assert!(has(&found, "SINKING", "small"), "expected SINKING, got {found:?}");

    let good = "big = box(4, 4, 4, z0=0)\nsmall = box(1, 1, 1, z0=4)";
    assert!(!has_code(&hints(good), "SINKING"));
}

#[test]
fn faceless_triggers_on_bare_tall_blend_and_not_with_a_nose() {
    let bad = "body = limb(points=[(0, 0, 0, 0.4), (0, 0, 2.0, 0.4)])";
    let found = hints(bad);
    assert!(has(&found, "FACELESS", "body"), "expected FACELESS, got {found:?}");

    let good = "body = limb(points=[(0, 0, 0, 0.4), (0, 0, 2.0, 0.4)])\n\
                nose = sphere(0.1) | move(0, -0.45, 2.1)";
    assert!(!has_code(&hints(good), "FACELESS"));
}

#[test]
fn tiny_triggers_on_speck_and_not_on_normal_part() {
    let bad = "big = box(10, 10, 1, z0=0)\nspeck = sphere(0.005) | move(0, 0, 2)";
    let found = hints(bad);
    assert!(has(&found, "TINY", "speck"), "expected TINY, got {found:?}");

    let good = "big = box(10, 10, 1, z0=0)\nball = sphere(0.5) | move(0, 0, 2)";
    assert!(!has_code(&hints(good), "TINY"));
}

#[test]
fn untextured_triggers_next_to_painted_part_and_not_in_plain_cad() {
    let bad = "a = box(2, 2, 2, z0=0) | mat(\"steel\", color=(0.5, 0.6, 0.8), metallic=0.5)\n\
               b = box(4, 4, 0.5, z0=-0.5)";
    let found = hints(bad);
    assert!(has(&found, "UNTEXTURED", "b"), "expected UNTEXTURED, got {found:?}");

    let good = "a = box(2, 2, 2, z0=0)\nb = box(4, 4, 0.5, z0=-0.5)";
    assert!(!has_code(&hints(good), "UNTEXTURED"));
}

#[test]
fn allow_silences_each_hint_kind() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "ground = box(10, 10, 0.2, z0=0)\nblock = box(1, 1, 1, z0=1.2)\nallow(\"floating\", \"block\")",
            "FLOATING",
            "block",
        ),
        (
            "big = box(4, 4, 4, z0=0)\nsmall = box(1, 1, 1, z0=1)\nallow(\"sinking\", \"small\")",
            "SINKING",
            "small",
        ),
        (
            "body = limb(points=[(0, 0, 0, 0.4), (0, 0, 2.0, 0.4)])\nallow(\"faceless\", \"body\")",
            "FACELESS",
            "body",
        ),
        (
            "big = box(10, 10, 1, z0=0)\nspeck = sphere(0.005) | move(0, 0, 2)\nallow(\"tiny\", \"speck\")",
            "TINY",
            "speck",
        ),
        (
            "a = box(2, 2, 2, z0=0) | mat(\"steel\", color=(0.5, 0.6, 0.8), metallic=0.5)\n\
             b = box(4, 4, 0.5, z0=-0.5)\nallow(\"untextured\", \"b\")",
            "UNTEXTURED",
            "b",
        ),
    ];
    for (code, kind, part) in cases {
        let found = hints(code);
        assert!(!has(&found, kind, part), "allow() must silence {kind} on {part}, got {found:?}");
    }

    let cat_allowed = format!("{GLUED_CAT}\nallow(\"blockout\", \"*\")");
    assert!(!has_code(&hints(&cat_allowed), "BLOCKOUT"));
}
