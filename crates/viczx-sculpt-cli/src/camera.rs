use viczx_sculpt_core::render::{encode_gif_loop, render_camera_png_bytes, render_camera_rgb, Camera, RgbFrame};
use viczx_sculpt_core::{Scene, SceneError};
use std::fs;
use std::path::Path;

pub fn render(scene: &Scene, all: bool, path: &Path, png: &Path) -> Result<(), SceneError> {
    let bytes = fs::read(path).map_err(|e| SceneError::OpFailed(format!("read {}: {e}", path.display())))?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| SceneError::OpFailed(format!("camera {}: {e}", path.display())))?;
    let cameras = camera_frames(value).map_err(|e| SceneError::OpFailed(format!("camera {}: {e}", path.display())))?;
    let mesh = if all {
        scene.merged_scene_mesh()?
    } else {
        scene.merged_mesh(None)?
    };
    if let [camera] = cameras.as_slice() {
        let image = render_camera_png_bytes(&mesh, camera).map_err(SceneError::OpFailed)?;
        return fs::write(png, image).map_err(|e| SceneError::OpFailed(format!("write {}: {e}", png.display())));
    }
    let is_gif = png.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    if is_gif {
        let frames = cameras
            .iter()
            .map(|c| render_camera_rgb(&mesh, c))
            .collect::<Result<Vec<RgbFrame>, String>>()
            .map_err(SceneError::OpFailed)?;
        let bytes = encode_gif_loop(&frames, 4).map_err(SceneError::OpFailed)?;
        return fs::write(png, bytes).map_err(|e| SceneError::OpFailed(format!("write {}: {e}", png.display())));
    }
    let stem = png.file_stem().and_then(|s| s.to_str()).unwrap_or("frame");
    let dir = png.parent().unwrap_or_else(|| Path::new(""));
    for (i, camera) in cameras.iter().enumerate() {
        let image = render_camera_png_bytes(&mesh, camera).map_err(SceneError::OpFailed)?;
        let path = dir.join(format!("{stem}_{i:03}.png"));
        fs::write(&path, image).map_err(|e| SceneError::OpFailed(format!("write {}: {e}", path.display())))?;
    }
    Ok(())
}

/// A camera file holds one frame, a list of frames, or a path:
/// `{"keys": [{"eye": [..], "target": [..]}, ..], "frames": 48, "width": .., "height": .., "fov_y_degrees": ..}`.
/// A path glides through its keys with eased Catmull-Rom curves; `"loop": true` returns to the first key.
fn camera_frames(value: serde_json::Value) -> Result<Vec<Camera>, String> {
    if value.is_array() {
        let frames: Vec<Camera> = serde_json::from_value(value).map_err(|e| e.to_string())?;
        if frames.is_empty() {
            return Err("the camera list is empty".into());
        }
        return Ok(frames);
    }
    if value.get("keys").is_none() {
        return Ok(vec![serde_json::from_value(value).map_err(|e| e.to_string())?]);
    }
    let num = |k: &str| value.get(k).and_then(serde_json::Value::as_f64);
    let width = num("width").unwrap_or(800.0) as usize;
    let height = num("height").unwrap_or(600.0) as usize;
    let fov = num("fov_y_degrees").unwrap_or(40.0);
    let frames = num("frames").unwrap_or(48.0).clamp(2.0, 600.0) as usize;
    let looped = value.get("loop").and_then(serde_json::Value::as_bool).unwrap_or(false);
    let up = value
        .get("up")
        .and_then(|u| serde_json::from_value::<[f64; 3]>(u.clone()).ok())
        .unwrap_or([0.0, 0.0, 1.0]);
    let mut keys: Vec<([f64; 3], [f64; 3])> = Vec::new();
    for k in value["keys"].as_array().ok_or("keys must be a list")? {
        let eye: [f64; 3] = serde_json::from_value(k["eye"].clone()).map_err(|e| format!("key eye: {e}"))?;
        let target: [f64; 3] = serde_json::from_value(k["target"].clone()).map_err(|e| format!("key target: {e}"))?;
        keys.push((eye, target));
    }
    if keys.len() < 2 {
        return Err("a camera path needs at least two keys".into());
    }
    if looped {
        keys.push(keys[0]);
    }
    let n = keys.len();
    let at = |i: isize| -> ([f64; 3], [f64; 3]) {
        if looped {
            keys[i.rem_euclid((n - 1) as isize) as usize]
        } else {
            keys[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let cr = |a: f64, b: f64, c: f64, d: f64, t: f64| {
        0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
    };
    let mut out = Vec::with_capacity(frames);
    let last = if looped { frames } else { frames - 1 };
    for f in 0..frames {
        let s = f as f64 / last as f64 * (n - 1) as f64;
        let seg = (s.floor() as isize).min(n as isize - 2);
        let t = s - seg as f64;
        let t = t * t * (3.0 - 2.0 * t);
        let (p0, p1, p2, p3) = (at(seg - 1), at(seg), at(seg + 1), at(seg + 2));
        let eye = [0, 1, 2].map(|k| cr(p0.0[k], p1.0[k], p2.0[k], p3.0[k], t));
        let target = [0, 1, 2].map(|k| cr(p0.1[k], p1.1[k], p2.1[k], p3.1[k], t));
        out.push(Camera { eye, target, up, width, height, ortho_height: None, fov_y_degrees: Some(fov) });
    }
    Ok(out)
}

/// Write `frames` square PNGs (`<stem>_000.png` ..) orbiting the model about Z at a fixed 25 degree elevation.
/// A `.gif` target instead receives one looping animated GIF with all frames.
pub fn turntable(scene: &Scene, all: bool, png: &Path, frames: usize, size: usize) -> Result<(), SceneError> {
    const FOV_Y_DEG: f64 = 35.0;
    const ELEVATION_DEG: f64 = 25.0;
    let mesh = if all {
        scene.merged_scene_mesh()?
    } else {
        scene.merged_mesh(None)?
    };
    if mesh.verts.is_empty() {
        return Err(SceneError::OpFailed("turntable: mesh has no vertices".into()));
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for v in &mesh.verts {
        for (k, c) in [v.x, v.y, v.z].into_iter().enumerate() {
            lo[k] = lo[k].min(c);
            hi[k] = hi[k].max(c);
        }
    }
    let center = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
    let radius = [0, 1, 2]
        .map(|k| 0.5 * (hi[k] - lo[k]))
        .iter()
        .map(|h| h * h)
        .sum::<f64>()
        .sqrt()
        .max(1e-9);
    // Distance so a bounding sphere of `radius` fits the vertical field of view, with a small margin.
    let distance = radius / (FOV_Y_DEG.to_radians() * 0.5).sin() * 1.1;
    let el = ELEVATION_DEG.to_radians();
    let stem = png.file_stem().and_then(|s| s.to_str()).unwrap_or("turntable");
    let dir = png.parent().unwrap_or_else(|| Path::new(""));
    let is_gif = png.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let mut gif_frames: Vec<RgbFrame> = Vec::with_capacity(if is_gif { frames } else { 0 });
    for i in 0..frames {
        let az = std::f64::consts::TAU * i as f64 / frames as f64;
        let eye = [
            center[0] + distance * el.cos() * az.cos(),
            center[1] + distance * el.cos() * az.sin(),
            center[2] + distance * el.sin(),
        ];
        let camera = Camera {
            eye,
            target: center,
            up: [0.0, 0.0, 1.0],
            width: size,
            height: size,
            ortho_height: None,
            fov_y_degrees: Some(FOV_Y_DEG),
        };
        if is_gif {
            gif_frames.push(render_camera_rgb(&mesh, &camera).map_err(SceneError::OpFailed)?);
            continue;
        }
        let image = render_camera_png_bytes(&mesh, &camera).map_err(SceneError::OpFailed)?;
        let path = dir.join(format!("{stem}_{i:03}.png"));
        fs::write(&path, image)
            .map_err(|e| SceneError::OpFailed(format!("write {}: {e}", path.display())))?;
    }
    if is_gif {
        // 4 cs per frame: about 25 frames per second, looping forever.
        let bytes = encode_gif_loop(&gif_frames, 4).map_err(SceneError::OpFailed)?;
        fs::write(png, bytes).map_err(|e| SceneError::OpFailed(format!("write {}: {e}", png.display())))?;
    }
    Ok(())
}
