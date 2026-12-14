use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_viczx-sculpt")
}

fn run_stdin(args: &[&str], script: &str) -> Output {
    let mut child = Command::new(bin())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn viczx-sculpt");
    child.stdin.as_mut().expect("test setup").write_all(script.as_bytes()).expect("test setup");
    child.wait_with_output().expect("test setup")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("viczx_paint_test_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("test setup");
    dir
}

#[test]
fn layer_before_paint_is_a_clear_error() {
    let out = run_stdin(&["eval"], "a = box(1, 1, 1) | layer(\"solid\", colors=[(1, 0, 0)], mask=\"up\")\n");
    assert!(!out.status.success(), "layer() on an unpainted part must fail");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("call paint(...) before layer(...)"), "unexpected message: {err}");
}

#[test]
fn paint_command_textures_an_exported_glb() {
    let dir = scratch("paint");
    let model = dir.join("model.glb");
    let script = dir.join("paint.sculta");
    let painted = dir.join("painted.glb");
    let png = dir.join("painted.png");

    let made = run_stdin(
        &["eval", "--scene", "--out", model.to_str().expect("test setup")],
        "body = box(20, 20, 10, z0=0)\n",
    );
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));

    std::fs::write(
        &script,
        "model = model | paint(\"noise\", colors=[(0.5, 0.3, 0.1), (0.9, 0.6, 0.3)], scale=2)\n\
         model = model | layer(\"solid\", colors=[(1, 1, 1)], mask=\"up\", soft=0.1)\n",
    )
    .expect("test setup");

    let out = Command::new(bin())
        .args([
            "paint",
            model.to_str().expect("test setup"),
            script.to_str().expect("test setup"),
            "--out",
            painted.to_str().expect("test setup"),
            "--render",
            png.to_str().expect("test setup"),
            "--view",
            "iso",
            "--size",
            "128",
        ])
        .output()
        .expect("test setup");
    assert!(out.status.success(), "paint failed: {}", String::from_utf8_lossy(&out.stderr));

    let glb = std::fs::read(&painted).expect("painted.glb written");
    assert!(contains(&glb, b"\"images\""), "painted GLB should embed baked textures");
    assert!(png.is_file(), "preview PNG written");
    let _ = std::fs::remove_dir_all(&dir);
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}
