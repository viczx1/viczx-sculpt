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
  <img src="assets/showcase/retro_pc_night.jpg" width="96%" alt="A dark bedroom at night in a green haze: a beige CRT computer glows on a wooden desk beside a lamp, with city lights through the window blinds">
</p>
<p align="center"><b><a href="https://viczx1.github.io/viczx-sculpt/rooms/retro-pc/">Walk around this room in your browser</a></b></p>

Every object in that room, from the keyboard keys and the ball mouse to the desktop on the CRT and the city
through the blinds, comes from one 150-line script, [`examples/retro_pc/retro_pc.vzs`](examples/retro_pc/retro_pc.vzs).
viczx-sculpt makes the geometry and paints every texture with formulas; the browser viewer adds the night grade.

<p align="center">
  <img src="assets/showcase/retro_pc_flythrough.gif" width="96%" alt="The camera glides through the same room in daylight colours: across the desk, up to the CRT screen, over to the window and back">
</p>

## Four more scenes, one script each

<p align="center">
  <img src="assets/showcase/kitchen.png" width="48%" alt="A kitchen counter with wooden cabinets, a stove with an orange kettle, a sink, mugs and a fruit bowl under a pendant lamp and a window">
  <img src="assets/showcase/zen_garden.png" width="48%" alt="A raked gravel garden with mossy rocks, a stone lantern, a red maple, a bamboo fence, stepping stones, a koi pond and a wooden deck">
  <img src="assets/showcase/neon_alley.png" width="48%" alt="A brick alley with a NOODLES 24H sign, a fire escape ladder, an air-conditioning unit, a dumpster and crates">
  <img src="assets/showcase/garage.png" width="48%" alt="A garage workshop with a pegboard of tools, a workbench with a vice, a red tool chest, a bicycle, tyres and shelves of paint cans">
</p>

Kitchen, zen garden, neon alley and garage: each is one file in [`examples/environments/`](examples/environments),
built and checked watertight with `viczx-sculpt eval --strict --scene`, and rendered here by the built-in renderer
(no GPU). The fly-through above is the same renderer: give `--camera` a few key positions and a `.gif` and it
animates the path.

It handles precise mechanical parts and organic models alike: smooth creatures, painted textures, rigs
and game assets. See [What it adds](#what-it-adds).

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
viczx-sculpt eval --scene --out fox.glb --render fox.png fox.vzs
```

`limb` draws a tapered chain through points and radii, `blend` melts shapes into one smooth closed skin, and
`paint` puts a texture on it that ends up in the `.glb`. The full fox, with legs and tail, is
[`examples/creature.vzs`](examples/creature.vzs).

## Animals in one line, any object with general tools

<p align="center">
  <img src="assets/showcase/creatures.png" width="48%" alt="An orange tabby cat, a tuxedo kitten, a golden dog and a dalmatian puppy, all sitting">
  <img src="assets/showcase/water_bottle.png" width="48%" alt="A translucent blue reusable water bottle with grip ribs and a knurled cap, from four sides">
  <img src="assets/showcase/creatures_standing.png" width="48%" alt="The same four animals standing: a striped tabby cat, a tuxedo kitten, a golden dog and a dalmatian puppy">
  <img src="assets/showcase/turntable_cat.gif" width="30%" alt="An orange tabby cat turning slowly on a turntable">
  <img src="assets/showcase/recipes.png" width="66%" alt="Eight everyday objects: a mug, a water bottle, a chair, a teapot, a pine tree, a sword, a snowman and a ringed planet">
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

## What it adds

| Feature | How |
|---|---|
| Smooth organic shapes instead of seams between parts | `limb`, `blend` |
| Procedural textures | `paint`, `layer`, texture expressions, photo projection, baked into `.glb` |
| Rigging and animation | `rig`, `pose`, `anim` |
| Loops over lists, indexing | `[f(a, b) for (a, b) in pairs]`, `xs[i]`, `len()` |
| Single-sided sheets | `plane()`, `sheet(..., t=0)` |
| Textures kept on `.glb` import, image materials | done |
| Camera and lights in the `.glb` | `camera()`, `light()` |
| A way to mark intended overlaps | `allow("overlap", "rock_*", "ground")`; repeated copies no longer warn |
| Raising the size limits for big meshes | `--max-faces`, `--max-import-mb` |
| Fonts, helical gears, hull and offset, DXF, turntables | `text3d(font=)`, `gear(helix=)`, `hull()`, `offset2d()`, `.dxf`, `--turntable` |
| Boolean cuts that used to leave holes | retried automatically |
| Scattering copies over a surface | `scatter(rock, on=ground, n=30)` |
| Buildings | `wall(openings=[...])`, `roof()`, `column()`, `arch()`, `stairs()` |
| People | `human(pose="stand"\|"sit"\|"t")` |
| 30 ready-made everyday objects | [`examples/recipes/`](examples/recipes) |
| Try it in the browser, nothing to install | [playground](https://viczx1.github.io/viczx-sculpt/) |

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
- [`docs/`](docs): reference guides and tutorials.

## Contributing

Code, example models, recipes and "this doesn't look like the thing" reports are all welcome. Start with
[CONTRIBUTING.md](CONTRIBUTING.md) and the [good first issues](https://github.com/viczx1/viczx-sculpt/issues?q=is%3Aopen+label%3A%22good+first+issue%22).
Security problems: see [SECURITY.md](SECURITY.md).

## License and credits

GPL-3.0-or-later. viczx-sculpt started as a fork of [Sculta](https://github.com/wrong-nebula/sculta) by
wrong-nebula, and the original copyright in that code remains with its authors; see [NOTICE.md](NOTICE.md)
and [LICENSE](LICENSE).
