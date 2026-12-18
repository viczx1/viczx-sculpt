# viczx-sculpt

viczx-sculpt is a modified version (a fork) of **Sculta** by wrong-nebula,
https://github.com/wrong-nebula/sculta, taken at version 0.4.6 on 10 December 2026.

Sculta is free software under the GNU General Public License, version 3 or later, and so is viczx-sculpt.
See `LICENSE`. All original copyright remains with its authors.

## Changes in this version (2026-12-10)

- Renamed the crates, binaries and package to viczx-sculpt (old script files still open).
- New operations: `displace(amp, scale, seed, octaves)`, `budget(tris)`, `uv_box(scale)`.
- New primitives: `rock(r, segs, seed, rough)`, `terrain(sx, sy, height, nx, ny, seed, base)`,
  `stairs(width, depth, height, steps)`.
- OBJ export now writes texture coordinates (`vt`).
- `--quick` (with `--no-strict`) skips the report's surface-overlap checks: about 2.8x faster on a large
  terrain and 1.9x on a mixed script on the machine it was measured on, with identical geometry.
- Release builds use full link-time optimisation.
- Fixed a test that assumed a Unix `/tmp` folder and failed on Windows.

## Changes in 0.7.0 (2026-12-18)

- Preview renderer: sky and sun lighting with soft sun shadows, a ground plane (`--no-ground` to hide it), reflective
  metals, filmic tone mapping, a 16:9 auto-framed `--view hero`, `--camera` on `eval`, and `--turntable N` with a
  `.gif` target for one looping animation.
- Self-critique hints in `--critique` and MCP lint: BLOCKOUT, UNTEXTURED, FLOATING, SINKING, FACELESS and TINY, each
  with a fix suggestion and an `allow()` kind; silent on clean models.
- `creature(..., pose="standing")`; `hexgrid3`/`bricks3` triplanar texture functions; inward `offset2d` drops folds;
  bright glow keeps its strength in `.glb`; fur shades like the skin and stays off the eyelids; a warning when a part
  is hidden by its `_` name; `--glb-quantize` for smaller `.glb` files.

## Changes in 0.6.0 (2026-12-14)

- `creature("cat"|"kitten"|"dog"|"puppy", coat=, size=, rig=)`: sitting animals from measured proportions, with
  faces and region-painted coats (method contributed from another modelling session); `| fur(length=, count=)`.
- General shaping: `rings()` superellipse lofts, `smooth_profile()`, `displace(expr=)` geometry from texture
  formulas, `ribs()`, `wrap()`.
- `material("preset")` with 40 physical presets and the glTF clearcoat, sheen, specular, volume and anisotropy
  extensions.
- CI fixes from the original rename: the print and CAD add-ons accept the old script extension again; the STEP verifier option;
  Intel macOS release builds on macOS 14.

## Changes in 0.5.0 (2026-12-14)

- `blend` and `limb`: smooth organic skins from closed meshes and tapered chains.
- `paint`: procedural textures shown in previews and baked into base colour, roughness/metallic and normal maps in `.glb`.
- `rig`, `pose`, `anim`: bones with automatic skin weights, posing and keyframed rotations, exported as a glTF skin
  with animations. Coarse meshes are sliced along the bones so they bend at the joints.
- Language: list comprehensions over any list with tuple unpacking, `xs[i]` indexing (negative from the end), `len()`,
  `[a, b] | union()`.
- `plane()` and `sheet(..., t=0)`: single-sided open surfaces, exported double-sided, accepted by strict mode.
- `hull()`, `offset2d()`, `gear(helix=)`, `text3d(font=)` (TrueType/OpenType through `ttf-parser`).
- `camera()` and `light()` in scene `.glb` exports (KHR_lights_punctual; light strength in Blender units).
- `.glb` import keeps UVs and base-colour images; `mat(image=)` applies an image texture.
- `.dxf` export (three orthographic views); `--turntable N` renders; `--max-faces`, `--max-import-mb` and the
  matching environment variables raise the size limits.
- `allow(kind, part, other)` marks intended overlaps, gaps, thin parts and separate shells; three or more identical
  shells in one part no longer warn; the contact check covers eight times as many pairs.
- Booleans that would leave open edges are retried once in a mirrored frame.
- Layered painting: `layer(...)` with masks (up/down/side, direction, height, sphere/box regions, cavity, edges,
  noise), a texture expression language (`paint(expr=...)`, `layer(expr=...)`), and photo projection
  (`layer("image", image=, project=)`, PNG/JPEG through `png` and `jpeg-decoder`). Emissive maps in `.glb`.
- `viczx-sculpt paint model.glb script --out out.glb` textures existing models; `--uv-map` and `--bake-dir` export
  the UV layout and the baked texture images.
- `stick(base, dir=)` seats small parts on a surface; `add()` warns when the added shape is buried.

The prebuilt WebAssembly module of the original is not included: it did not contain these changes.
Rebuild it with `npm run build:wasm` (needs the wasm32 target) before publishing an npm package.

## Changes in 0.9.0

- Script files now use the `.vzs` extension (old script files still open). Leftover upstream names, links and sample metadata were removed; the credit above stays.
- `scatter(item, on=..., n=, seed=, mask=)` places copies across a surface (rocks, grass, rivets).
- Building kit: `column`, `arch`, `wall(openings=[...])`, `roof(style="gable"|"hip")`.
- `human(height, build, pose="stand"|"sit"|"t")`: a smooth base figure to refine.
- 30 everyday recipes in `examples/recipes/`, each checked by a test.
- A browser playground (`docs/playground/`), deployed to GitHub Pages by `.github/workflows/pages.yml`.

## Changes in 0.9.1

- macOS downloads (Apple Silicon and Intel): the release workflow now builds on macos-15, since GitHub no longer offers macos-14.
