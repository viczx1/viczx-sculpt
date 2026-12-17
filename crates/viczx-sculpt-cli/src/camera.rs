use viczx_sculpt_core::render::{encode_gif_loop, render_camera_png_bytes, render_camera_rgb, Camera, RgbFrame};
use viczx_sculpt_core::{Scene, SceneError};
use std::fs;
use std::path::Path;

pub fn render(scene: &Scene, all: bool, path: &Path, png: &Path) -> Result<(), SceneError> {
    let camera: Camera = serde_json::from_slice(
        &fs::read(path)
            .map_err(|e| SceneError::OpFailed(format!("read {}: {e}", path.display())))?,
    )
    .map_err(|e| SceneError::OpFailed(format!("camera {}: {e}", path.display())))?;
    let mesh = if all {
        scene.merged_scene_mesh()?
    } else {
        scene.merged_mesh(None)?
    };
    let image = render_camera_png_bytes(&mesh, &camera).map_err(SceneError::OpFailed)?;
    fs::write(png, image).map_err(|e| SceneError::OpFailed(format!("write {}: {e}", png.display())))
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
