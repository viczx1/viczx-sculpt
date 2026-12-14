//! `--uv-map`, `--bake-dir` and image projection through the CLI.

use std::io::Write;
use std::path::{Path, PathBuf};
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
    let dir = std::env::temp_dir().join(format!("viczx_texout_test_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("test setup");
    dir
}

fn assert_png(path: &Path) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{} missing: {e}", path.display()));
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']), "{} is not a PNG", path.display());
}

/// Copy the committed example image into `dir` and return its path.
fn copy_example_image(dir: &Path) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/assets/projection_grid.png");
    let dst = dir.join("projection_grid.png");
    std::fs::copy(&src, &dst).unwrap_or_else(|e| panic!("copy {}: {e}", src.display()));
    dst
}

#[test]
fn uv_map_and_bake_dir_write_the_expected_files() {
    let dir = scratch("maps");
    let uv = dir.join("uv.png");
    let bake = dir.join("bake");
    let out = run_stdin(
        &[
            "eval",
            "--scene",
            "--uv-map",
            uv.to_str().expect("test setup"),
            "--bake-dir",
            bake.to_str().expect("test setup"),
        ],
        "plate = box(2, 1, 2) | paint(\"wood\", scale=0.2)\nball = sphere(0.6, at=(3, 0, 0)) | paint(\"stone\")\n",
    );
    assert!(out.status.success(), "eval failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_png(&uv);
    for part in ["plate", "ball"] {
        for map in ["basecolor", "roughmetal", "normal"] {
            assert_png(&bake.join(format!("{part}_{map}.png")));
        }
    }
}

#[test]
fn uv_map_skips_untextured_scenes_with_a_note() {
    let dir = scratch("untextured");
    let uv = dir.join("uv.png");
    let out = run_stdin(&["eval", "--uv-map", uv.to_str().expect("test setup")], "a = box(1, 1, 1)\n");
    assert!(out.status.success(), "eval failed: {}", String::from_utf8_lossy(&out.stderr));
    assert!(!uv.exists(), "no textured part means no UV sheet");
    assert!(String::from_utf8_lossy(&out.stderr).contains("no part has a texture"));
}

#[test]
fn uv_map_rejects_a_non_png_path() {
    let out = run_stdin(&["eval", "--uv-map", "layout.svg"], "a = box(1, 1, 1) | paint(\"wood\")\n");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("png"));
}

#[test]
fn projected_image_is_baked_into_the_base_colour_map() {
    let dir = scratch("project");
    let image = copy_example_image(&dir);
    let bake = dir.join("bake");
    let script = format!(
        "plate = box(2, 0.3, 2) | paint(\"solid\", colors=[(0.5,0.5,0.5)]) | layer(\"image\", image=\"{}\", project=(0,1,0), up=(0,0,1), size=2)\n",
        image.to_str().expect("test setup").replace('\\', "/")
    );
    let out = run_stdin(
        &["eval", "--allow-import-dir", dir.to_str().expect("test setup"), "--bake-dir", bake.to_str().expect("test setup")],
        &script,
    );
    assert!(out.status.success(), "eval failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_png(&bake.join("plate_basecolor.png"));
}

#[test]
fn missing_projection_image_is_a_clear_error() {
    let out = run_stdin(
        &["eval"],
        "a = box(1, 1, 1) | paint(\"wood\") | layer(\"image\", image=\"no_such_photo.png\", project=(0,1,0))\n",
    );
    assert!(!out.status.success(), "a missing image must fail");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no_such_photo.png"), "error should name the file: {err}");
}

#[test]
fn image_layer_needs_a_projection_direction() {
    let out = run_stdin(&["eval"], "a = box(1, 1, 1) | paint(\"wood\") | layer(\"image\", image=\"x.png\")\n");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("project"));
}
