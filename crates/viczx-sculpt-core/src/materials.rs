//! Physically based material presets used by `material("name", ...)`.
//!
//! Colours are display sRGB (converted to linear on glTF export). Values follow the usual
//! real-world PBR reference ranges: dielectrics have `metallic = 0` with `F0 ~ 0.04`, metals use
//! their linear F0 tint as `color` with `metallic = 1`, and transmissive materials set `ior`,
//! `thickness` and an absorption colour so coloured glass or water reads correctly in Blender,
//! Godot, Unity, Unreal and three.js.

use crate::mesh::Material;

/// Preset names grouped for documentation and the swatch grid, in display order.
pub const PRESET_GROUPS: &[(&str, &[&str])] = &[
    (
        "plastics",
        &[
            "clear_plastic",
            "frosted_plastic",
            "tinted_plastic",
            "glossy_plastic",
            "matte_plastic",
            "rubber",
            "silicone",
            "car_paint",
        ],
    ),
    ("glass and liquids", &["glass", "frosted_glass", "tinted_glass", "water", "ice"]),
    (
        "metals",
        &[
            "chrome",
            "polished_steel",
            "brushed_steel",
            "aluminium",
            "anodized_aluminium",
            "gold",
            "copper",
            "brass",
            "bronze",
            "iron",
        ],
    ),
    ("ceramics and stone", &["ceramic_glazed", "porcelain", "terracotta", "concrete", "marble_polished"]),
    ("wood and paper", &["wood_varnished", "wood_raw", "paper", "cardboard"]),
    ("fabrics", &["cotton", "denim", "velvet", "silk", "leather"]),
    ("organic", &["skin", "wax", "jade"]),
];

/// All preset names in group order.
pub fn preset_names() -> Vec<&'static str> {
    PRESET_GROUPS.iter().flat_map(|(_, names)| names.iter().copied()).collect()
}

/// Build the material for a preset name, or `None` if the name is not a preset.
pub fn preset(name: &str) -> Option<Material> {
    let n = name;
    let m = match name {
        // Plastics: dielectric, F0 ~ 0.04.
        "clear_plastic" => Material { transmission: 0.6, ior: 1.49, thickness: 0.1, ..base(n, [0.96, 0.97, 0.98], 0.0, 0.05) },
        "frosted_plastic" => Material { transmission: 0.15, thickness: 0.3, ior: 1.49, ..base(n, [0.2, 0.6, 0.9], 0.0, 0.45) },
        "tinted_plastic" => Material { clearcoat: 0.3, clearcoat_roughness: 0.1, ..base(n, [0.8, 0.2, 0.2], 0.0, 0.3) },
        "glossy_plastic" => Material { clearcoat: 0.2, clearcoat_roughness: 0.05, ..base(n, [0.8, 0.8, 0.8], 0.0, 0.12) },
        "matte_plastic" => base(n, [0.7, 0.7, 0.7], 0.0, 0.8),
        "rubber" => base(n, [0.05, 0.05, 0.05], 0.0, 0.9),
        "silicone" => Material { transmission: 0.1, thickness: 0.5, ..base(n, [0.9, 0.9, 0.92], 0.0, 0.4) },
        "car_paint" => Material { clearcoat: 1.0, clearcoat_roughness: 0.03, ..base(n, [0.6, 0.06, 0.06], 0.0, 0.35) },

        // Glass and liquids: transmission with IOR, thickness, and absorption for tint.
        "glass" => Material {
            transmission: 1.0,
            ior: 1.52,
            thickness: 0.1,
            attenuation_color: [0.9, 0.97, 0.95],
            attenuation_distance: 2.0,
            ..base(n, [1.0, 1.0, 1.0], 0.0, 0.0)
        },
        "frosted_glass" => Material {
            transmission: 1.0,
            ior: 1.52,
            thickness: 0.1,
            attenuation_color: [0.9, 0.97, 0.95],
            attenuation_distance: 2.0,
            ..base(n, [1.0, 1.0, 1.0], 0.0, 0.35)
        },
        "tinted_glass" => Material {
            transmission: 1.0,
            ior: 1.52,
            thickness: 0.1,
            attenuation_color: [0.4, 0.75, 0.55],
            attenuation_distance: 0.3,
            ..base(n, [0.4, 0.75, 0.55], 0.0, 0.0)
        },
        "water" => Material {
            transmission: 1.0,
            ior: 1.33,
            thickness: 0.2,
            attenuation_color: [0.7, 0.9, 1.0],
            attenuation_distance: 1.0,
            ..base(n, [0.85, 0.95, 1.0], 0.0, 0.0)
        },
        "ice" => Material {
            transmission: 0.8,
            ior: 1.31,
            thickness: 0.2,
            attenuation_color: [0.8, 0.92, 1.0],
            attenuation_distance: 0.8,
            ..base(n, [0.9, 0.96, 1.0], 0.0, 0.12)
        },

        // Metals: color is the sRGB form of the linear F0 tint, metallic = 1.
        "chrome" => base(n, [0.77, 0.78, 0.78], 1.0, 0.05),
        "polished_steel" => base(n, [0.7, 0.71, 0.72], 1.0, 0.22),
        "brushed_steel" => Material { anisotropy: 0.8, anisotropy_rotation: 0.0, ..base(n, [0.66, 0.67, 0.68], 1.0, 0.4) },
        "aluminium" => base(n, [0.93, 0.93, 0.94], 1.0, 0.3),
        "anodized_aluminium" => base(n, [0.35, 0.42, 0.62], 1.0, 0.35),
        "gold" => base(n, [1.0, 0.89, 0.6], 1.0, 0.2),
        "copper" => base(n, [0.98, 0.81, 0.76], 1.0, 0.25),
        "brass" => base(n, [0.95, 0.88, 0.66], 1.0, 0.25),
        "bronze" => base(n, [0.83, 0.72, 0.55], 1.0, 0.3),
        "iron" => base(n, [0.72, 0.72, 0.73], 1.0, 0.5),

        // Ceramics and stone.
        "ceramic_glazed" => Material { clearcoat: 0.8, clearcoat_roughness: 0.03, ..base(n, [0.92, 0.9, 0.86], 0.0, 0.15) },
        "porcelain" => Material { thickness: 0.3, attenuation_color: [0.97, 0.95, 0.9], attenuation_distance: 0.5, ..base(n, [0.96, 0.95, 0.93], 0.0, 0.25) },
        "terracotta" => base(n, [0.72, 0.38, 0.24], 0.0, 0.9),
        "concrete" => base(n, [0.55, 0.54, 0.52], 0.0, 0.95),
        "marble_polished" => Material { clearcoat: 0.5, clearcoat_roughness: 0.05, ..base(n, [0.92, 0.9, 0.87], 0.0, 0.12) },

        // Wood and paper.
        "wood_varnished" => Material { clearcoat: 0.5, clearcoat_roughness: 0.1, ..base(n, [0.55, 0.35, 0.2], 0.0, 0.35) },
        "wood_raw" => base(n, [0.6, 0.42, 0.25], 0.0, 0.75),
        "paper" => base(n, [0.95, 0.94, 0.9], 0.0, 0.9),
        "cardboard" => base(n, [0.7, 0.56, 0.38], 0.0, 0.95),

        // Fabrics: sheen gives the grazing-angle fibre glow.
        "cotton" => Material { sheen_color: [0.6, 0.6, 0.6], sheen_roughness: 0.5, ..base(n, [0.9, 0.9, 0.88], 0.0, 0.9) },
        "denim" => Material { sheen_color: [0.35, 0.42, 0.55], sheen_roughness: 0.5, ..base(n, [0.22, 0.3, 0.45], 0.0, 0.85) },
        "velvet" => Material { sheen_color: [0.7, 0.35, 0.4], sheen_roughness: 0.35, ..base(n, [0.35, 0.08, 0.12], 0.0, 0.9) },
        "silk" => Material { sheen_color: [0.9, 0.85, 0.8], sheen_roughness: 0.4, ..base(n, [0.85, 0.75, 0.6], 0.0, 0.35) },
        "leather" => Material { clearcoat: 0.2, clearcoat_roughness: 0.3, ..base(n, [0.3, 0.17, 0.1], 0.0, 0.45) },

        // Organic: low transmission with absorption as a cheap subsurface look.
        "skin" => Material {
            transmission: 0.05,
            thickness: 0.4,
            attenuation_color: [0.9, 0.4, 0.3],
            attenuation_distance: 0.2,
            ..base(n, [0.86, 0.66, 0.55], 0.0, 0.5)
        },
        "wax" => Material {
            transmission: 0.25,
            ior: 1.44,
            thickness: 0.5,
            attenuation_color: [0.95, 0.85, 0.5],
            attenuation_distance: 0.8,
            ..base(n, [0.95, 0.92, 0.8], 0.0, 0.4)
        },
        "jade" => Material {
            transmission: 0.5,
            ior: 1.6,
            thickness: 0.5,
            attenuation_color: [0.4, 0.8, 0.5],
            attenuation_distance: 0.6,
            ..base(n, [0.45, 0.75, 0.55], 0.0, 0.2)
        },
        _ => return None,
    };
    Some(m)
}

/// Shared starting point: opaque, default IOR and no extensions.
fn base(name: &str, rgb: [f32; 3], metallic: f32, roughness: f32) -> Material {
    Material {
        name: name.into(),
        color: [rgb[0], rgb[1], rgb[2], 1.0],
        metallic,
        roughness,
        ..Material::default()
    }
}

/// Closest preset name to `name` (edit distance at most 3), for "did you mean" messages.
pub fn suggest(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    preset_names()
        .into_iter()
        .map(|p| (edit_distance(&lower, p), p))
        .filter(|(d, _)| *d <= 3)
        .min_by_key(|(d, _)| *d)
        .map(|(_, p)| p)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != *cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_preset_resolves() {
        let names = preset_names();
        assert_eq!(names.len(), 40);
        for n in names {
            let m = preset(n).expect("listed preset must resolve");
            assert_eq!(m.name, n);
        }
        assert!(preset("steel").is_none());
    }

    #[test]
    fn suggests_close_names() {
        assert_eq!(suggest("frosted_plastc"), Some("frosted_plastic"));
        assert_eq!(suggest("zzzzzzzz"), None);
    }
}
