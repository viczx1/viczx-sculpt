# viczx-sculpt

viczx-sculpt is a modified version (a fork) of **Sculta** by wrong-nebula,
https://github.com/wrong-nebula/sculta, taken at version 0.4.6 on 10 December 2026.

Sculta is free software under the GNU General Public License, version 3 or later, and so is viczx-sculpt.
See `LICENSE`. All original copyright remains with its authors.

## Changes in this version (2026-12-10)

- Renamed the crates, binaries and package to viczx-sculpt (`.sculta` script files still open).
- New operations: `displace(amp, scale, seed, octaves)`, `budget(tris)`, `uv_box(scale)`.
- New primitives: `rock(r, segs, seed, rough)`, `terrain(sx, sy, height, nx, ny, seed, base)`,
  `stairs(width, depth, height, steps)`.
- OBJ export now writes texture coordinates (`vt`).
- `--quick` (with `--no-strict`) skips the report's surface-overlap checks: about 2.8x faster on a large
  terrain and 1.9x on a mixed script on the machine it was measured on, with identical geometry.
- Release builds use full link-time optimisation.
- Fixed a test that assumed a Unix `/tmp` folder and failed on Windows.

## Changes (2026-12-14)

- `blend` and `limb`: smooth organic skins from closed meshes and tapered chains.
- `paint`: procedural textures shown in previews and baked into base colour, roughness/metallic and normal maps in `.glb`.

The prebuilt WebAssembly module of the original is not included: it did not contain these changes.
Rebuild it with `npm run build:wasm` (needs the wasm32 target) before publishing an npm package.
