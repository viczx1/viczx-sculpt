//! `--max-faces` limit enforcement and `--turntable` PNG sequences on `viczx-sculpt`.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn run_with_stdin(args: &[&str], stdin_data: &str) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_viczx-sculpt"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn viczx-sculpt binary");
    if let Err(e) = child.stdin.as_mut().expect("test setup").write_all(stdin_data.as_bytes()) {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    let out = child.wait_with_output().expect("test setup");
    (
        out.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        ),
    )
}

fn scratch_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("viczx_limits_turntable_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("test setup: create scratch dir");
    dir
}

#[test]
fn max_faces_flag_rejects_sphere_and_names_the_limit() {
    let (code, text) = run_with_stdin(&["eval", "--max-faces", "10", "-"], "sphere(1)\n");
    assert_ne!(code, 0, "expected failure, got output: {text}");
    assert!(
        text.contains("max face budget") && text.contains("--max-faces"),
        "error should name the face limit and its flag: {text}"
    );
}

#[test]
fn turntable_writes_numbered_pngs() {
    let dir = scratch_dir("turntable");
    let png = dir.join("model.png");
    let (code, text) = run_with_stdin(
        &[
            "eval",
            "--turntable",
            "4",
            "--render",
            png.to_str().expect("utf-8 test path"),
            "--size",
            "64",
            "-",
        ],
        "box(1, 1, 1)\n",
    );
    assert_eq!(code, 0, "turntable failed: {text}");
    for i in 0..4 {
        let frame = dir.join(format!("model_{i:03}.png"));
        let bytes = std::fs::read(&frame).unwrap_or_else(|e| panic!("missing {}: {e}", frame.display()));
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{} is not a PNG", frame.display());
    }
    assert!(!dir.join("model_004.png").exists(), "exactly 4 frames expected");
    let _ = std::fs::remove_dir_all(&dir);
}
