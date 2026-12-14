//! Projection painting: an image projected onto a surface is baked into the UV atlas.

use viczx_sculpt_core::image_io::decode_rgb8;
use viczx_sculpt_core::math::Vec3;
use viczx_sculpt_core::primitives::make_box;
use viczx_sculpt_core::texture::{self, Layer, Pattern, Projection, Texture};
use viczx_sculpt_core::{Material, PolyMesh};

/// 16x8 RGB JPEG, left half red and right half blue (quality 100, no chroma subsampling).
const SPLIT_JPG: &[u8] = include_bytes!("fixtures/split.jpg");

/// A 4x2 PNG, left half red and right half blue.
fn split_png() -> Vec<u8> {
    let (w, h) = (4u32, 2u32);
    let mut rgb = Vec::new();
    for _ in 0..h {
        for x in 0..w {
            rgb.extend_from_slice(if x < w / 2 { &[255, 0, 0] } else { &[0, 0, 255] });
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(&rgb).expect("PNG pixels");
    drop(writer);
    out
}

fn grey_texture() -> Texture {
    let (mut t, _, _) = texture::preset("noise").expect("test setup");
    t.pattern = Pattern::Solid;
    t.colors = vec![[0.5, 0.5, 0.5]];
    t.res = 64;
    t
}

/// A 2 x 1 x 2 box (thin in y) with the split image projected from -Y, the front face.
fn projected_box(backfaces: bool) -> PolyMesh {
    let mut mesh = make_box(2.0, 1.0, 2.0, 1);
    let mut proj = Projection::new("split.png", split_png(), [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).expect("test setup");
    proj.backfaces = backfaces;
    proj.place(None, None, &mesh.verts).expect("test setup");
    let layer = Layer {
        tex: grey_texture(),
        opacity: 1.0,
        roughness: None,
        metallic: None,
        masks: Vec::new(),
        soft: 0.05,
        invert: false,
        projection: Some(proj),
    };
    let mut base = grey_texture();
    base.layers.push(layer);
    mesh.materials.push(Material { name: "photo".into(), texture: Some(Box::new(base)), ..Material::default() });
    mesh
}

/// Atlas colour (0..255) at a UV point, using the baker's mapping (v flipped).
fn atlas_at(base: &[u8], res: usize, uv: [f64; 2]) -> [u8; 3] {
    let x = ((uv[0] * res as f64).floor().max(0.0) as usize).min(res - 1);
    let y = (((1.0 - uv[1]) * res as f64).floor().max(0.0) as usize).min(res - 1);
    let i = (y * res + x) * 3;
    [base[i], base[i + 1], base[i + 2]]
}

fn is_red(c: [u8; 3]) -> bool {
    c[0] > 180 && c[2] < 80
}

fn is_blue(c: [u8; 3]) -> bool {
    c[2] > 180 && c[0] < 80
}

fn is_grey(c: [u8; 3]) -> bool {
    c.iter().all(|&v| (v as i32 - 128).abs() <= 2)
}

/// Visit points spread over every triangle of the baked mesh: (flat face normal, 3D point, UV point).
/// Each triangle is sampled on a barycentric grid, so a quad face gives many samples.
fn for_each_sample(mesh: &PolyMesh, mut visit: impl FnMut(Vec3, Vec3, [f64; 2])) {
    const STEPS: usize = 6;
    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.uvs.len() != f.verts.len() {
            continue;
        }
        let n = mesh.face_normal(fi);
        for tri in mesh.triangulate_face_corners(fi) {
            let pos = tri.map(|k| mesh.verts[f.verts[k]]);
            let uv = tri.map(|k| f.uvs[k]);
            for i in 0..=STEPS {
                for j in 0..=(STEPS - i) {
                    let (a, b) = (i as f64 / STEPS as f64, j as f64 / STEPS as f64);
                    let w = [1.0 - a - b, a, b];
                    let p = pos[0] * w[0] + pos[1] * w[1] + pos[2] * w[2];
                    let uc = [0, 1].map(|c| (0..3).map(|k| uv[k][c] as f64 * w[k]).sum());
                    visit(n, p, uc);
                }
            }
        }
    }
}

#[test]
fn front_projection_bakes_left_red_and_right_blue_on_the_front_face() {
    let mesh = projected_box(false);
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("textured mesh bakes");
    let res = raw.res;
    let mut checked = 0;
    for_each_sample(&raw.mesh, |n, pc, uc| {
        if n.y < -0.99 {
            // skip the points near the centre line, where the two halves meet
            if pc.x.abs() < 0.3 {
                return;
            }
            let got = atlas_at(&raw.base, res, uc);
            if pc.x < 0.0 {
                assert!(is_red(got), "x={:.2} should be red, got {got:?}", pc.x);
            } else {
                assert!(is_blue(got), "x={:.2} should be blue, got {got:?}", pc.x);
            }
            checked += 1;
        }
    });
    assert!(checked > 30, "expected many front-face samples, got {checked}");
}

#[test]
fn back_faces_keep_the_base_colour_without_backfaces() {
    let mesh = projected_box(false);
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("test setup");
    let res = raw.res;
    let mut back = 0;
    for_each_sample(&raw.mesh, |n, _, uc| {
        if n.y > 0.99 {
            back += 1;
            assert!(is_grey(atlas_at(&raw.base, res, uc)), "back face must stay grey");
        }
    });
    assert!(back > 0, "the box has a back face");
}

#[test]
fn backfaces_true_also_projects_onto_the_back() {
    let mesh = projected_box(true);
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("test setup");
    let res = raw.res;
    let mut coloured = 0;
    for_each_sample(&raw.mesh, |n, _, uc| {
        if n.y > 0.99 && !is_grey(atlas_at(&raw.base, res, uc)) {
            coloured += 1;
        }
    });
    assert!(coloured > 0, "backfaces=true should colour the back face");
}

#[test]
fn png_and_jpeg_both_decode_to_rgb() {
    let png = decode_rgb8(&split_png()).expect("test setup");
    assert_eq!((png.width, png.height), (4, 2));
    assert_eq!(&png.rgb[0..3], &[255, 0, 0]);
    assert_eq!(&png.rgb[png.rgb.len() - 3..], &[0, 0, 255], "bottom-right pixel is blue");

    let jpg = decode_rgb8(SPLIT_JPG).expect("test setup");
    assert_eq!((jpg.width, jpg.height), (16, 8));
    let at = |x: usize, y: usize| {
        let i = (y * jpg.width + x) * 3;
        [jpg.rgb[i], jpg.rgb[i + 1], jpg.rgb[i + 2]]
    };
    assert!(is_red(at(2, 4)), "JPEG left half should be red, got {:?}", at(2, 4));
    assert!(is_blue(at(13, 4)), "JPEG right half should be blue, got {:?}", at(13, 4));
}

#[test]
fn projected_jpeg_bakes_like_png() {
    let mut mesh = make_box(2.0, 1.0, 2.0, 1);
    let mut proj = Projection::new("split.jpg", SPLIT_JPG.to_vec(), [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).expect("test setup");
    proj.place(None, None, &mesh.verts).expect("test setup");
    let mut base = grey_texture();
    base.layers.push(Layer {
        tex: grey_texture(),
        opacity: 1.0,
        roughness: None,
        metallic: None,
        masks: Vec::new(),
        soft: 0.05,
        invert: false,
        projection: Some(proj),
    });
    mesh.materials.push(Material { name: "photo".into(), texture: Some(Box::new(base)), ..Material::default() });
    let raw = texture::bake_raw(&mesh).expect("test setup").expect("test setup");
    let res = raw.res;
    let mut left = 0;
    let mut right = 0;
    for_each_sample(&raw.mesh, |n, pc, uc| {
        if n.y < -0.99 && pc.x.abs() > 0.3 {
            let got = atlas_at(&raw.base, res, uc);
            if pc.x < 0.0 && is_red(got) {
                left += 1;
            }
            if pc.x > 0.0 && is_blue(got) {
                right += 1;
            }
        }
    });
    assert!(left > 5 && right > 5, "JPEG projection should bake red left and blue right ({left}, {right})");
}

#[test]
fn projected_layer_round_trips_through_serde_without_pixels() {
    let mesh = projected_box(false);
    let base = mesh.materials[0].texture.as_deref().expect("test setup").clone();
    let json = serde_json::to_string(&base).expect("test setup");
    assert!(json.contains("split.png"), "the image path is serialised");
    let back: Texture = serde_json::from_str(&json).expect("test setup");
    // the pixels are not serialised, so the restored layer paints nothing and shows the base colour
    let s = back.shade(Vec3::new(-0.5, -0.5, 0.5), Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, -1.0, 0.0), 0.0, 0.5, 0.0);
    assert!((s.color[0] - 0.5).abs() < 1e-3);
}

#[test]
fn missing_or_bad_projection_inputs_are_errors() {
    assert!(Projection::new("x.png", b"not an image".to_vec(), [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).is_err());
    assert!(Projection::new("x.png", split_png(), [0.0; 3], [0.0, 0.0, 1.0]).is_err());
    assert!(Projection::new("x.png", split_png(), [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]).is_err());
}
