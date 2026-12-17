//! Preview renderer: sun shadows, metal colour, hero framing and byte-identical output.

use viczx_sculpt_core::mesh::{Material, PolyMesh};
use viczx_sculpt_core::primitives::{make_box, make_sphere};
use viczx_sculpt_core::render::{hero_camera, render_camera_rgb, render_view_png_bytes, RgbFrame};

fn lum(px: &[u8]) -> f32 {
    0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2])
}

/// Shift a mesh so its lowest point sits on `z0`.
fn stand_on(mesh: &mut PolyMesh, z0: f64) {
    let lo = mesh.verts.iter().map(|v| v.z).fold(f64::INFINITY, f64::min);
    for v in &mut mesh.verts {
        v.z += z0 - lo;
    }
}

fn paint(mesh: &mut PolyMesh, mat: Material) {
    mesh.materials = vec![mat];
    for f in &mut mesh.faces {
        f.mat_id = 0;
    }
}

fn png_size(png: &[u8]) -> (u32, u32) {
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    (w, h)
}

fn plate_material() -> Material {
    Material {
        name: "plate".into(),
        color: [0.85, 0.85, 0.85, 1.0],
        roughness: 0.8,
        ..Material::default()
    }
}

#[test]
fn sphere_on_plate_casts_a_shadow() {
    // A flat plate (bottom at z = 0) with a red ball hovering above it. The plate has a flat base,
    // so no extra floor is drawn: the plate top is the receiver.
    let mut plate = make_box(6.0, 6.0, 0.4, 2);
    stand_on(&mut plate, 0.0);
    paint(&mut plate, plate_material());
    let mut ball = make_sphere(0.5, 32, 20, 1);
    stand_on(&mut ball, 1.2);
    paint(&mut ball, paint_red());
    let mut both = plate.clone();
    let offset = both.verts.len();
    both.verts.extend(ball.verts.iter().copied());
    both.faces.extend(ball.faces.iter().cloned().map(|mut f| {
        for v in &mut f.verts {
            *v += offset;
        }
        f
    }));
    both.materials = vec![plate_material(), paint_red()];
    for f in &mut both.faces[plate.faces.len()..] {
        f.mat_id = 1;
    }
    let cam = hero_camera(&both, 320).expect("camera");
    let with = render_camera_rgb(&both, &cam).expect("with ball");
    let without = render_camera_rgb(&plate, &cam).expect("plate only");
    let mut shadowed = 0usize;
    for (a, b) in with.rgb.chunks_exact(3).zip(without.rgb.chunks_exact(3)) {
        let is_ball = f32::from(a[0]) - f32::from(a[1]) > 60.0;
        if !is_ball && lum(b) - lum(a) > 20.0 {
            shadowed += 1;
        }
    }
    assert!(shadowed > 50, "expected a visible shadow on the plate, got {shadowed} darker pixels");
}

fn paint_red() -> Material {
    Material { name: "red".into(), color: [0.9, 0.1, 0.1, 1.0], roughness: 0.6, ..Material::default() }
}

#[test]
fn gold_sphere_reads_as_gold_not_olive() {
    let mut ball = make_sphere(1.0, 40, 24, 3);
    stand_on(&mut ball, -1.0);
    paint(
        &mut ball,
        Material {
            name: "gold".into(),
            color: [1.0, 0.78, 0.34, 1.0],
            metallic: 1.0,
            roughness: 0.3,
            ..Material::default()
        },
    );
    let cam = hero_camera(&ball, 320).expect("camera");
    let img = render_camera_rgb(&ball, &cam).expect("render");
    let (mut r, mut g, mut b, mut n) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for px in img.rgb.chunks_exact(3) {
        // Gold pixels: clearly warmer than blue. Background and ground are near neutral.
        if f32::from(px[0]) - f32::from(px[2]) > 25.0 {
            r += f64::from(px[0]);
            g += f64::from(px[1]);
            b += f64::from(px[2]);
            n += 1;
        }
    }
    assert!(n > 500, "gold sphere should cover many pixels, got {n}");
    let (r, g, b) = (r / n as f64, g / n as f64, b / n as f64);
    assert!(r > 90.0, "gold should be bright enough, mean red {r:.1}");
    assert!(g < 0.9 * r, "gold must not be olive: mean r {r:.1} g {g:.1} b {b:.1}");
    assert!(g > 0.35 * r, "gold must keep some green: mean r {r:.1} g {g:.1} b {b:.1}");
    assert!(b < 0.6 * g, "gold must be warm: mean g {g:.1} b {b:.1}");
}

#[test]
fn hero_view_is_16_by_9_and_fills_the_frame() {
    let mut ball = make_sphere(1.0, 24, 16, 1);
    stand_on(&mut ball, 0.0);
    let png = render_view_png_bytes(&ball, 320, "hero").expect("hero png");
    assert_eq!(png_size(&png), (320, 180));

    let cam = hero_camera(&ball, 320).expect("camera");
    let img: RgbFrame = render_camera_rgb(&ball, &cam).expect("rgb");
    assert_eq!((img.width, img.height), (320, 180));
    let (mut y0, mut y1) = (usize::MAX, 0usize);
    for (i, px) in img.rgb.chunks_exact(3).enumerate() {
        if lum(px) < 215.0 {
            let y = i / img.width;
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
    }
    let span = y1.saturating_sub(y0) + 1;
    assert!(span * 10 >= img.height * 6, "scene should fill most of the frame height, rows {span} of {}", img.height);
}

#[test]
fn renders_are_byte_identical_across_runs() {
    let mut plate = make_box(6.0, 6.0, 0.4, 2);
    stand_on(&mut plate, 0.0);
    paint(&mut plate, plate_material());
    let mut ball = make_sphere(0.5, 24, 16, 1);
    stand_on(&mut ball, 1.0);
    paint(&mut ball, paint_red());
    let mut scene = plate;
    let offset = scene.verts.len();
    scene.verts.extend(ball.verts.iter().copied());
    scene.faces.extend(ball.faces.iter().cloned().map(|mut f| {
        for v in &mut f.verts {
            *v += offset;
        }
        f
    }));
    for view in ["hero", "quad", "iso"] {
        let a = render_view_png_bytes(&scene, 256, view).expect("first");
        let b = render_view_png_bytes(&scene, 256, view).expect("second");
        assert_eq!(a, b, "view {view} must be deterministic");
    }
}
