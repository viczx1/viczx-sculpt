# viczx-sculpt: text-to-3D modelling engine for AI agents

[![CI](https://github.com/viczx1/viczx-sculpt/actions/workflows/ci.yml/badge.svg)](https://github.com/viczx1/viczx-sculpt/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/viczx1/viczx-sculpt)](https://github.com/viczx1/viczx-sculpt/releases)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
[![Good first issues](https://img.shields.io/github/issues/viczx1/viczx-sculpt/good%20first%20issue?label=good%20first%20issues)](https://github.com/viczx1/viczx-sculpt/issues?q=is%3Aopen+label%3A%22good+first+issue%22)

**Write a few lines of text, get a real 3D model.** viczx-sculpt is a small (about 4 MB) open-source 3D modelling
engine, written in Rust, built for AI agents (it ships an MCP server) and for people who would rather describe a
model than drag vertices. It makes smooth organic shapes, generates PBR textures from code or projected photos,
rigs and animates models, and exports glTF/GLB, OBJ, STL, 3MF, STEP and DXF files that open in Blender, Godot,
Unity, Unreal, slicers and CAD tools. It needs no GPU and no Blender install.

<p align="center">
  <img src="assets/showcase/fox_blender.png" width="32%" alt="A sitting fox with fur texture on a grassy disc, opened in Blender">
  <img src="assets/showcase/tree.png" width="32%" alt="A tree with a bark trunk and a leafy canopy on a dirt base">
  <img src="assets/showcase/chest.png" width="32%" alt="A wooden treasure chest with metal bands and a gold lock on a tiled floor">
  <img src="assets/showcase/vase.png" width="32%" alt="A blue and white glazed jug with a handle and spout on a wooden board">
  <img src="assets/showcase/landscape.png" width="32%" alt="A square of grassy rolling ground with soil sides and four boulders">
  <img src="assets/showcase/textures.png" width="32%" alt="Nineteen balls, each showing a different procedural texture">
</p>

Every picture above is one short script in [`examples/`](examples). The fox was opened in Blender; the others
come from the built-in preview renderer.

viczx-sculpt is a fork of [Sculta](https://github.com/wrong-nebula/sculta) by wrong-nebula, a fast, strict
engine for mechanical parts. viczx-sculpt keeps all of that and adds what Sculta users kept asking for:
organic shapes, textures, rigging and game-asset tools. See [What's new](#whats-new-compared-with-sculta).

## A model in seven lines

```
body = limb([(0,0.25,0.55,0.34), (0,-0.05,0.85,0.30), (0,-0.22,1.12,0.20)], k=0.1)
head = limb([(0,-0.30,1.38,0.24), (0,-0.62,1.28,0.08)])
_ear = limb([(0.14,-0.24,1.55,0.085), (0.22,-0.22,1.86,0.012)])
fox  = blend(body, head, _ear, mirror(_ear, x, union=false), k=0.09, res=96)
     | paint("noise", colors=[(0.62,0.26,0.07),(0.93,0.55,0.2)], scale=0.14, bump=0.012)
del("body")
del("head")
```

```
viczx-sculpt eval --scene --out fox.glb --render fox.png fox.sculta
```

`limb` draws a tapered chain through points and radii, `blend` melts shapes into one smooth closed skin, and
`paint` puts a texture on it that ends up in the `.glb`. The full fox, with legs and tail, is
[`examples/creature.sculta`](examples/creature.sculta).

## Same prompt, different result

<p align="center">
  <img src="assets/showcase/comparison_baseline_vs_viczx.png" width="90%" alt="Three columns of a cat, a potted cactus and a sword. Left: made from separate glued shapes. Middle and right: the cat and cactus are single smooth sculpted forms, the right-hand cat textured">
</p>

The same three requests ("a sitting cat", "a potted cactus", "a sword"), given to the same AI model (Claude Haiku)
with each version's guide. Left: the original engine, where the cat is balls and tubes glued together. Middle and
right: viczx-sculpt, where the cat is one sculpted form, textured in the latest run. It still isn't perfect (this
cat has no face yet), but it is a model rather than a pile of shapes.

## Animals in one line, any object with general tools

<p align="center">
  <img src="assets/showcase/creatures.png" width="48%" alt="An orange tabby cat, a tuxedo kitten, a golden dog and a dalmatian puppy, all sitting">
  <img src="assets/showcase/water_bottle.png" width="48%" alt="A translucent blue reusable water bottle with grip ribs and a knurled cap, from four sides">
  <img src="assets/showcase/creatures_standing.png" width="48%" alt="The same four animals standing: a striped tabby cat, a tuxedo kitten, a golden dog and a dalmatian puppy">
  <img src="assets/showcase/turntable_cat.gif" width="30%" alt="An orange tabby cat turning slowly on a turntable">
</p>

`creature("cat", coat="orange_tabby")` builds a sitting cat, kitten, dog or puppy from proven proportions, with a real
face (eyes with slit or round pupils, glint, nose, whiskers) and a coat painted by body region (tabby, tuxedo, calico,
siamese, golden, dalmatian, husky...). `| fur()` adds tufts that keep the face clear.

For everything else there are general shaping tools: `rings()` lofts superellipse cross-sections (round to rounded
square) for bottles, phones, soap and car bodies; `smooth_profile()` for lathed shapes; `displace(expr=...)` turns a
texture formula into real geometry; `ribs()` adds grips and knurling; `wrap()` bends labels around curved surfaces.
The water bottle above is six lines. `material("frosted_plastic")` and 39 other physical presets (glass, water,
metals, ceramics, fabrics, skin, car paint) export the right glTF settings for transparency, clearcoat and sheen.

## Textures as formulas

<p align="center">
  <img src="assets/showcase/texture_expressions.png" width="60%" alt="Four balls: veined marble, green reptile scales, chipped red paint over rusty steel, and black rock with glowing lava cracks">
</p>

Each ball is one line of `paint(expr="...")`: marble veins, reptile scales, chipped paint over rust, and glowing
lava. Expressions, layers with shape-aware masks (moss on top, dirt in creases, wear on edges) and projected photos
all bake into the model's UV atlas as colour, roughness/metal, normal and emissive maps.

## Install

**Download** a ready-made program for Windows, macOS or Linux from the
[Releases](../../releases) page, unzip it, and put `viczx-sculpt` somewhere on your `PATH`.

**Or build it** with [Rust](https://rustup.rs):

```
git clone https://github.com/viczx1/viczx-sculpt.git
cd viczx-sculpt
cargo build --release
```

The programs land in `target/release/`: `viczx-sculpt` (command line) and `viczx-sculpt-mcp` (for AI agents).

Or install straight from the repository: `cargo install --git https://github.com/viczx1/viczx-sculpt viczx-sculpt-cli viczx-sculpt-mcp`.
On macOS, build from source for now; Mac downloads are coming.

## Use it from an AI agent

viczx-sculpt ships an [MCP](https://modelcontextprotocol.io) server, so Claude Code, Cursor, Codex and other
MCP clients can model with it directly. Point your client at the program:

```json
{
  "mcpServers": {
    "viczx-sculpt": { "command": "C:/path/to/viczx-sculpt-mcp.exe" }
  }
}
```

The agent gets four tools (`eval`, `inspect`, `tx`, `export`) and a compact language reference. Give it
[`SKILL.md`](SKILL.md) as well: it teaches the working method that turns "a fox" into a fox rather than a
stack of balls, which is to shape each form, blend them, paint, then render and look before finishing.

Agents with a shell can skip MCP and run `viczx-sculpt spec` to read the language, then `viczx-sculpt eval`.

## What it can do

| Area | Highlights |
|---|---|
| **Shapes** | box, cylinder, sphere, torus, cone, lathe (`revolve`), `loft`, `sweep`, `tube`, threads, involute and helical gears, 3D text in any TrueType font, terrain, rocks, stairs |
| **Organic** | `limb` chains and `blend` with a smooth fillet radius, `cut=` to carve while blending, `tris=` to cap the triangle count; `creature()` for cats and dogs; `fur()` |
| **Products** | `rings()` superellipse lofts, `smooth_profile()`, `displace(expr=)`, `ribs()`, `wrap()`, `stick()` to seat details on surfaces |
| **Materials** | `material(...)` with 40 physical presets; glTF transmission, volume, clearcoat, sheen, specular and anisotropy |
| **Hard surface** | watertight booleans (`add`, `cut`, `intersect`), bevels, shell, subdivision, mirror and arrays, convex `hull`, 2D `offset2d` |
| **Textures** | `paint` with 19 presets or your own formula (`expr=`); `layer` with masks (up, cavity, edges, height, regions, noise); photo projection; baked into colour, roughness/metal, normal and emissive maps; `--uv-map` and `--bake-dir` to see and edit them |
| **Animation** | `rig` with automatic skin weights, `pose`, keyframed `anim`; exported as a glTF skin with animations |
| **Scenes** | named parts, groups, instancing, `camera` and `light` in the `.glb`, single-sided `plane` and sheets for leaves and cloth |
| **Checks** | every solid is checked closed and manifold; `lint` finds floating pieces, paper-thin walls and parts that pass through each other; `allow(...)` marks deliberate overlaps |
| **Export** | `.glb`, `.obj`, `.stl`, `.3mf`, `.step` (exact CAD surfaces), `.dxf`, `.svg` blueprints, `.blend` (through a local Blender), `.png` previews and turntables |

The core language reference is under 300 words: run `viczx-sculpt spec`, or read [`SKILL.md`](SKILL.md).

## What's new compared with Sculta

| Sculta users asked for | viczx-sculpt |
|---|---|
| Smooth organic shapes instead of seams between parts ([#135](https://github.com/wrong-nebula/sculta/issues/135), [#337](https://github.com/wrong-nebula/sculta/issues/337)) | `limb`, `blend` |
| Procedural textures ([#334](https://github.com/wrong-nebula/sculta/issues/334)) | `paint`, `layer`, texture expressions, photo projection, baked into `.glb` |
| Rigging and animation ([#249](https://github.com/wrong-nebula/sculta/issues/249)) | `rig`, `pose`, `anim` |
| Loops over lists, indexing ([#167](https://github.com/wrong-nebula/sculta/issues/167)) | `[f(a, b) for (a, b) in pairs]`, `xs[i]`, `len()` |
| Single-sided sheets ([#167](https://github.com/wrong-nebula/sculta/issues/167)) | `plane()`, `sheet(..., t=0)` |
| Textures kept on `.glb` import, image materials ([#471](https://github.com/wrong-nebula/sculta/issues/471)) | done |
| Camera and lights in the `.glb` ([#472](https://github.com/wrong-nebula/sculta/issues/472)) | `camera()`, `light()` |
| A way to mark intended overlaps ([#458](https://github.com/wrong-nebula/sculta/issues/458), [#396](https://github.com/wrong-nebula/sculta/issues/396)) | `allow("overlap", "rock_*", "ground")`; repeated copies no longer warn |
| Raising the size limits for big meshes ([#196](https://github.com/wrong-nebula/sculta/issues/196)) | `--max-faces`, `--max-import-mb` |
| Fonts, helical gears, hull and offset, DXF, turntables ([#386](https://github.com/wrong-nebula/sculta/issues/386), [#466](https://github.com/wrong-nebula/sculta/issues/466), [#354](https://github.com/wrong-nebula/sculta/issues/354), [#338](https://github.com/wrong-nebula/sculta/issues/338), [#140](https://github.com/wrong-nebula/sculta/issues/140)) | `text3d(font=)`, `gear(helix=)`, `hull()`, `offset2d()`, `.dxf`, `--turntable` |
| A boolean cut that left a hole ([#161](https://github.com/wrong-nebula/sculta/issues/161)) | fixed |

The full change list is in [NOTICE.md](NOTICE.md).

## Limits

- It is a modelling engine, not a sculpting app: there are no brushes and no interactive viewport.
- The preview renderer is for checking shape and colour. For final images, open the `.glb` in Blender or a game engine.
- Very large meshes (millions of triangles) work but are slower than Blender; cutting hundreds of holes at once is slow.
- Rigging is basic: bones, automatic weights, rotation keys. No inverse kinematics or constraints yet.

## Documentation

- [`SKILL.md`](SKILL.md): how to model with it, with tested recipes. Start here.
- `viczx-sculpt spec`, plus `--topic deform|curves|uv|remesh|scene`: the language reference.
- [`AGENTS.md`](AGENTS.md): agent setup in more depth.
- [`docs/`](docs): reference guides inherited from Sculta. [`docs/sculta-upstream-readme.md`](docs/sculta-upstream-readme.md) is Sculta's own README, including its benchmarks, which were measured on Sculta and not repeated here.

## Contributing

Code, example models, recipes and "this doesn't look like the thing" reports are all welcome. Start with
[CONTRIBUTING.md](CONTRIBUTING.md) and the [good first issues](https://github.com/viczx1/viczx-sculpt/issues?q=is%3Aopen+label%3A%22good+first+issue%22).
Security problems: see [SECURITY.md](SECURITY.md).

## License and credits

GPL-3.0-or-later, the same as Sculta, which viczx-sculpt is built on. All original copyright remains with
Sculta's authors; see [NOTICE.md](NOTICE.md) and [LICENSE](LICENSE).
