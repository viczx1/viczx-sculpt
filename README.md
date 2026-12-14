# viczx-sculpt

**Write a few lines of text, get a real 3D model.** viczx-sculpt is a small (about 4 MB) 3D modelling engine
built for AI agents and for people who would rather describe a model than drag vertices. It makes smooth
organic shapes, textures them from code, rigs and animates them, and exports files that open in Blender,
game engines, slicers and CAD tools. It needs no GPU and no Blender install.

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

## Install

**Download** a ready-made program for Windows, macOS or Linux from the
[Releases](../../releases) page, unzip it, and put `viczx-sculpt` somewhere on your `PATH`.

**Or build it** with [Rust](https://rustup.rs):

```
git clone <this repository's URL>
cd viczx-sculpt
cargo build --release
```

The programs land in `target/release/`: `viczx-sculpt` (command line) and `viczx-sculpt-mcp` (for AI agents).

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
| **Organic** | `limb` chains and `blend` with a smooth fillet radius, `cut=` to carve while blending, `tris=` to cap the triangle count |
| **Hard surface** | watertight booleans (`add`, `cut`, `intersect`), bevels, shell, subdivision, mirror and arrays, convex `hull`, 2D `offset2d` |
| **Textures** | `paint` with 19 presets (wood, marble, stone, brick, rust, bark, grass, lava...) or your own colours and patterns; baked into colour, roughness and normal maps; image textures with `mat(image=)` |
| **Animation** | `rig` with automatic skin weights, `pose`, keyframed `anim`; exported as a glTF skin with animations |
| **Scenes** | named parts, groups, instancing, `camera` and `light` in the `.glb`, single-sided `plane` and sheets for leaves and cloth |
| **Checks** | every solid is checked closed and manifold; `lint` finds floating pieces, paper-thin walls and parts that pass through each other; `allow(...)` marks deliberate overlaps |
| **Export** | `.glb`, `.obj`, `.stl`, `.3mf`, `.step` (exact CAD surfaces), `.dxf`, `.svg` blueprints, `.blend` (through a local Blender), `.png` previews and turntables |

The core language reference is under 300 words: run `viczx-sculpt spec`, or read [`SKILL.md`](SKILL.md).

## What's new compared with Sculta

| Sculta users asked for | viczx-sculpt |
|---|---|
| Smooth organic shapes instead of seams between parts ([#135](https://github.com/wrong-nebula/sculta/issues/135), [#337](https://github.com/wrong-nebula/sculta/issues/337)) | `limb`, `blend` |
| Procedural textures ([#334](https://github.com/wrong-nebula/sculta/issues/334)) | `paint`, baked into `.glb` |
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

## License and credits

GPL-3.0-or-later, the same as Sculta, which viczx-sculpt is built on. All original copyright remains with
Sculta's authors; see [NOTICE.md](NOTICE.md) and [LICENSE](LICENSE).
