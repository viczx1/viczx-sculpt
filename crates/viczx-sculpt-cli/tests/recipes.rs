//! Every script in `examples/recipes/` must build strictly as a scene.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn all_recipes_build_strict_scene() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/recipes");
    let mut scripts: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", root.display()))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "vzs"))
        .collect();
    scripts.sort();
    assert!(scripts.len() >= 30, "expected at least 30 recipes, found {}", scripts.len());

    let mut failures = Vec::new();
    for script in &scripts {
        let out = Command::new(env!("CARGO_BIN_EXE_viczx-sculpt"))
            .args(["eval", "--strict", "--scene"])
            .arg(script)
            .output()
            .expect("failed to run viczx-sculpt");
        if !out.status.success() {
            failures.push(format!(
                "{}: {}",
                script.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    assert!(failures.is_empty(), "recipes failed:\n{}", failures.join("\n"));
}
