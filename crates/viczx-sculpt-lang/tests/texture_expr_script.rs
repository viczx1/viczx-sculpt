//! `paint(expr=...)` and `layer(expr=...)` in scripts: valid programs run, typos fail on their line.

use viczx_sculpt_core::Scene;
use viczx_sculpt_lang::{eval_script, Dialect};

#[test]
fn paint_expr_typo_is_reported_on_its_script_line() {
    let src = r#"ball = sphere(1, segs=16)
ball = ball | paint(expr='v = fbm(p*3, 4); color = mix(rgb(1,1,1), rgb(0,0,0), nosie(p))')"#;
    let err = eval_script(&mut Scene::new(), Dialect::Pipe, src).unwrap_err();
    assert!(err.starts_with("line 2"), "{err}");
    assert!(err.contains("unknown function 'nosie'"), "{err}");
    assert!(err.contains("did you mean 'noise'?"), "{err}");
}

#[test]
fn layer_expr_typo_is_reported_on_its_script_line() {
    let src = r#"ball = sphere(1, segs=16) | paint("marble")
ball = ball | layer(expr='rough = 0.2; metal = clamp(p.z, 0, 1) * 1 +')"#;
    let err = eval_script(&mut Scene::new(), Dialect::Pipe, src).unwrap_err();
    assert!(err.starts_with("line 2"), "{err}");
    assert!(err.contains("texture expr"), "{err}");
}

#[test]
fn valid_paint_and_layer_expressions_run() {
    let src = r#"ball = sphere(1, segs=16) | paint(expr='color = mix(rgb(0.9,0.9,0.9), rgb(0.2,0.3,0.4), fbm(p*3, 4)); rough = 0.3')
ball = ball | layer(expr='glow = rgb(1, 0.5, 0) * step(0.6, cells2(p*4))', mask="up")"#;
    let mut scene = Scene::new();
    let obs = eval_script(&mut scene, Dialect::Pipe, src).expect("valid expressions run");
    assert!(obs.ok);
}
