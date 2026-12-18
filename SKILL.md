---
name: viczx-sculpt
description: Create, modify, inspect, render, and export watertight 3D polyhedral models in milliseconds using viczx-sculpt (a ~1.7 MB native / ~0.8 MB WASM pure-Rust headless 3D modeling engine). Use whenever a task involves 3D mesh/CAD generation, mechanical parts, gears, enclosures, brackets, threads, lofts, pipes, booleans, .glb/analytic B-Rep .step/.3mf/.stl/.obj/.blend export, 4-view .png studio previews, or dimensioned .svg engineering blueprints.
---

# viczx-sculpt — Headless 3D Modeling Skill

viczx-sculpt is a lightweight pure-Rust headless 3D modeling engine (~1.7 MB native / ~0.8 MB WASM) built for AI agents. It evaluates a compact declarative pipe language (`viczx-sculpt-Pipe`) into strict, watertight polyhedral solid geometry in ~5–17 ms with zero GPU required.

## Cross-engine goal planner

For a standalone CAD operation, use viczx-sculpt directly or define a viczx-sculpt product. For cross-engine work, request named outputs through `achieve`; a render can consume the viczx-sculpt mesh directly. [Goal planner guide](examples/goal-planner/README.md)

## 1. Choose Your Interface

### Option A — MCP Server (preferred for iterative modeling)
Connect the `viczx-sculpt-mcp` binary (from the [Releases](https://github.com/viczx1/viczx-sculpt/releases) download or `cargo build --release`):
```json
{
  "mcpServers": {
    "viczx-sculpt": {
      "command": "/absolute/path/to/viczx-sculpt-mcp"
    }
  }
}
```
Exposed tools (4 tools, 900 `o200k` tokens total, Native = WASM parity; optional `--log <path>` JSONL session journal):
- `eval` — Run transactional `viczx-sculpt-Pipe` code (`strict: true` auto-rolls back any non-manifold result) and return a delta-first spatial diff (`WT`, `NM`, `g`, `vol`, `bbox`, `size`, tags; collapses unchanged healthy parts on >2-part edits and reports `sync:` staleness when prior renders/exports are outdated). Pass `out: ["preview.png", "scene.glb"]` (plus `scene`, `size`, `view`) to build, render, and export in **1 turn**.
- `inspect` — Read scene invariants without mutating state, drill into one part (`part: "name"`), run deterministic craftsmanship lint + pairwise contact graph (`lint: true`), or load domain specs (`topic: "deform"|"curves"|"uv"|"remesh"|"scene"`).
- `tx` — Instant copy-on-write state control: `checkpoint`, `rollback`, `undo`, `reset`.
- `export` — Export to `.glb`, `.step`, `.3mf`, `.stl`, `.obj`, `.svg`, `.png` (studio render with shadows, tens of ms; `view="hero"` for a framed 3/4 shot), or `.blend` (via local Blender bridge); supports `paths: [...]` batching, `scene: true` multi-part export/render, and `view: "quad|front|back|right|left|top|iso"`.

### Option B — CLI (single-shot Unix pipes)
Use the `viczx-sculpt` binary:
```bash
viczx-sculpt spec                                       # Print ~485-token core language reference
viczx-sculpt spec --topic deform                        # Load advanced topic: deform | curves | uv | remesh | scene
viczx-sculpt spec --gbnf                                # Print GBNF grammar for constrained decoding
viczx-sculpt lint --json script.sculta                   # Deterministic Layer A lint + contact graph

# Multi-part export/render: ALWAYS pass --scene to include ALL named parts!
# (Omitting --scene exports ONLY the last-modified part.)
# --out: .glb, .blend, .obj, .3mf, .stl, or .step
# --render: --view quad|front|back|right|left|top|iso
viczx-sculpt eval --strict --critique --scene \
  --out scene.glb \
  --render preview.png \
  --draw blueprint.svg <<'EOF'
...viczx-sculpt-Pipe script...
EOF
```

---

## 2. Token-Efficient Modeling Workflow

Minimize round-trips and output tokens by treating `viczx-sculpt-Pipe` as a parametric script rather than stepping one primitive per turn:

1. **Batch the whole part or assembly into 1–2 `eval` calls.** Define shared parameters as scalars (which persist across MCP `eval` calls), reuse geometry with `def name(p1, p2=default) = expr` macros and `[expr for i in range(n)]` comprehensions, and prefix temporary cutters/helpers with `_` (`_tmp = ...`) so they stay local and never pollute `scene.parts` or `scene: true` exports.
2. **Set coordinates (Z-up) and unit upfront.** Numbers default to meters; for mm/in parts, start with `units("mm")` (or `viczx-sculpt eval --unit mm`) so `.3mf`/`.step` open at the right size (`.glb` scales to metres; `.stl`/`.obj` keep model units). Primitives center at `(0, 0, 0)` unless placed with `at=(x,y,z)` or `z0=Z` (`z0=` overrides Z if both are given).
3. **Skip routine checkpoints.** `eval` with `strict: true` (default) already auto-rolls back on any error or watertightness failure (`WT!=ok`, `NM>0`). Only call `tx(action="checkpoint", tag="...")` before genuinely risky or exploratory edits you may want to discard even if they succeed.
4. **Verify from the returned diff, then preview once.** Check `WT=ok NM=0`, `bbox`/`size`, `vol`, `genus`, and geometric queries (`clearance(a, b)`, `section(part, z)`) directly in the `eval` output. Preview the full assembly with `export({ path: "preview.png", scene: true })` (MCP) or `viczx-sculpt eval --scene --render preview.png ...` (CLI) — **never boolean-merge (`add`) separate scene parts just to export or preview them together**; `--scene` / `scene: true` exports all named parts with their materials intact.
5. **Clean up & export.** Remove unwanted parts with `del("name")`, then export with `--scene` (CLI) or `scene: true` (MCP) for multi-part assemblies (`.glb`, `.blend`, `.obj`, `.3mf`, `.stl`, `.step`, `.png`, `.svg`). Without `--scene` / `scene: true`, only the last-modified part exports.

---

## 3. viczx-sculpt-Pipe Language Reference

- **Syntax:** `name = expr | op | op` (multi-line `|` supported).
- **Parametric helpers:**
  - Persistent scalars across MCP `eval` calls (`m = 2.0`, `h = 8.0`; rolled back by `tx`).
  - Macros: `def name(p1, p2=default) = expr`
  - List comprehensions: `[expr for i in range(n)]` (`range(stop)`, `range(start, stop)`, `range(start, stop, step)`).
  - A list of meshes acts as its boolean union wherever a mesh is expected: `[cyl(0.1, 1, at=(i, 0, 0)) for i in range(5)] | flat()`, `union([a, b, c])`, `plate | cut(_holes)` with `_holes` a list of different cutters.
  - Local mesh helpers: `_tmp = ...` stays local to the script and is excluded from `scene.parts` and `scene: true` exports.
  - Delete named part: `del("name")`.
- **Math:** `+ - * / % sqrt sin cos tan asin acos atan atan2 abs pi floor ceil round min max clamp pow rand(i, seed=0)`; `%` is floored as in Python (`-1 % 3` is `2`) and `rand` is a seeded hash in `[0, 1)` of whole numbers (loop index, literal seed), so `at=[(i % 3, floor(i / 3), 0) for i in range(12)]` is a grid and `at=[(rand(i, 1), rand(i, 2), 0) for i in range(n)]` a repeatable scatter.
- **Common primitive kwargs:** `at=(x,y,z)` or `at=[(x,y,z), ...]` (batch), `z0=Z`, `rot=(rx,ry,rz)`.

### Primitives
| Primitive | Notes |
|---|---|
| `box(sx, sy, sz, at=, z0=)` | Axis-aligned box |
| `cyl(r, h, segs=32, axis=x\|y\|z, at=, z0=)` | Cylinder (`axis=x`, `y`, or `z` unquoted, default `z`; `segs=6` gives hex vertices at `k*60°`) |
| `cone(r0, r1, h)` | Frustum / cone |
| `sphere(r, segs=32, rings=)` | UV sphere (`rings` = latitude bands, default `max(segs/2, 12)`; set both low for a faceted ball) |
| `torus(R, r, segs=32, rings=)` | Major radius `R`, tube radius `r` (`segs` around the ring, `rings` around the tube, default `max(segs/2, 12)`; `segs=6, rings=4` is a low-poly ring) |
| `pipe(ro, ri, h)` | Hollow cylindrical tube (`segs=32`, 3..128) |
| `gear(teeth, module=1.0, h=1.0, pressure_angle=20, bore=0)` | Involute spur gear (tooth 0 on `+X`; mesh pair at center distance `m*(z1+z2)/2` with gear 2 rotated `180/z2` deg if `z2` is even, `0` deg if `z2` is odd) |
| `extrude2d([(x,y), ...], z0, z1, holes=)` | Extrude closed 2D polygon with optional inner holes |
| `revolve([(r,z), ...], segs=32)` | Lathe profile around Z (auto-closes at `r=0`; `segs` 3..128, so `segs=5` is a five-sided solid) |
| `loft([(z, [(x,y), ...]), ...], segs=24)` | Multi-section smooth loft (`segs` 8..128; warns if clamped) |
| `thread(r0, r1, pitch, turns)` | Watertight helical screw thread |
| `arc_tube(center=(x,y,z), rx=, rz=, start=-90, end=90, r=0.08)` | Curved handle / arc sweep |
| `tube([(x,y,z), ...], r=0.08)` | Polyline pipe sweep |
| `text3d("TEXT", height=0.3, depth=0.08)` | Watertight 3D extruded vector text |
| `load("path.glb\|obj\|stl")` | Import existing `.glb`, `.obj`, or `.stl` mesh (or uploaded asset key in `viczx-sculpt-server`) |

### Operations & Selectors
- **Booleans:** `add(b, at=)`, `cut(b, at=)`, `intersect(b)` — `at=[...]` runs fast batch CSG.
- **Features:**
  - `bevel(edges, w, segs=1)` — semantic selectors: `vertical`, `top_rim`, `bottom_rim`, `outer_rim`, `sharp`, `all` (never guess integer edge indices).
  - `shell(t, open_top=true)` — hollow solid with wall thickness `t`.
  - `subsurf(levels=1, crease=false)` — Catmull-Clark subdivision (`crease=true` preserves sharp rims).
  - `extrude(faces, d)` | `inset(faces, amt, depth=0)` — face selectors: `top`, `bottom`, `sides`, `all`.
  - `mirror(x|y|z)` | `pattern_linear(n, step=(dx,dy,dz))` / `array(n, step=)` | `pattern_radial(n, r=, axis=z)` / `radial(n, r=, axis=z)` | `decimate(ratio=0.5, faces=)` (QEM LOD reduction preserving watertightness)
- **Transforms & Relational Placement:**
  - `move(x, y, z)` | `rot(rx, ry, rz)` (degrees) | `scale(sx, sy, sz)`
  - `on(base)` (rests cleanly on top of `base`) | `align(x|y|z, min|center|max, val)` | `align_z0(z)`
- **Materials, State & Spatial Queries:**
  - `mat("name", color=(r,g,b[,a]), metallic=0.0, roughness=0.5, alpha=1.0, emissive=(r,g,b), emissive_strength=1.0, transmission=0.0, ior=1.5, double_sided=false, faces=)` | `color(r,g,b[,a], alpha=)`
    - Colors are display **sRGB** (`0..1`) and automatically converted to linear RGB in glTF `.glb` export (matching viczx-sculpt's PNG preview).
    - Use `alpha=0.25` (or `opacity=0.25` / 4-tuple `color=(1,1,1,0.25)`) for translucent steam/smoke/tinted glass (`alphaMode: "BLEND"` in `.glb`), `transmission=0.85, ior=1.33` for refractive water/glass (`KHR_materials_transmission`), and `emissive=(1.0, 0.78, 0.45), emissive_strength=2.0` for glowing lamps/shoji/screens.
  - `del("name")` — remove a named part from the scene.
  - `section(part, z)` — returns 2D cross-section loop count & area at plane `Z`.
  - `clearance(a, b)` — returns exact minimum 3D distance between parts `a` and `b`.
- **Advanced Topics (load via `viczx-sculpt spec --topic <name>` or MCP `inspect({ topic })`):**
  - `deform`: `solidify(t, offset=-1.0, open_top=false)`, `deform("bend"|"twist"|"taper"|"curve"|"lattice", ...)`
  - `curves`: `bezier([...])`, `nurbs([...])`, `sweep(profile2d, path3d, scale_end=, twist=)`
  - `uv`: `smooth(angle=35)`, `flat()`, `unwrap()`, `decimate(ratio=)`
  - `remesh`: `remesh(voxel_size=)`, `bisect(normal=, offset=)`
  - `scene`: multi-part `--scene` / `scene: true` exports across `.glb`, `.blend`, `.obj`, `.3mf`, `.stl`, `.step`, `.png`, `.svg`

---

## 4. Making it look like the thing asked for

A pile of intersecting primitives is not a model. Work in this order:

1. **Break the object into forms** and list them with sizes before writing code (body, head, legs; or seat, legs, back).
2. **Shape each form's silhouette** with `limb`, `revolve`, `loft`, `sweep`, `sheet` or `extrude2d`. Use plain primitives only for things that really are boxes, balls or tubes.
   - A torso is **one** `limb` chain along the spine (hips → chest → neck), not several stacked pieces: stacked pieces blend into visible "rolls".
   - Neighbouring radii in a chain should change gradually (no more than about 1.5x per point).
3. **Join them.** Organic (creatures, plants, rocks, cushions): `blend(..., k=)` with `k` about half the smaller radius where two forms meet (smaller `k` leaves a crease, larger melts detail away). Manufactured: `add`/`cut`, then `bevel`.
4. **Put small features on the surface, never by guessed coordinates.** Eyes, noses, buttons, rivets: place them roughly in front, colour them, then `| stick(head, dir=(0,-1,0))` (`dir` points out of the surface they sit on). If `add()` warns that "nothing visible was added", the part is buried: use `stick`.
5. **Texture every visible part** with `paint(...)` (and layers for markings). A flat `mat(color=)` is for metal, plastic and glass, not fur, skin, wood or stone.
6. **Render, look, and fix** before exporting: use `--view quad` to see front, side and top, and check the side that should face the viewer (a face must be visible). Do not report success without looking.

Before you finish, run the model with `--critique` (CLI) or `inspect` with `lint: true` (MCP). Silent output means it is clean. Every `HINT` line (`BLOCKOUT`, `UNTEXTURED`, `FLOATING`, `SINKING`, `FACELESS`, `TINY`) names a part and a fix: apply it, or silence a deliberate case with `allow("<kind>", "<part>")`.

### Materials

Pick the real material of the object: `material("preset", color=...)` says what the surface is made of, `paint(...)` says what pattern is on it. They combine: `paint(..., base="frosted_plastic")` keeps the painted colour and takes the preset's transmission, clearcoat and sheen. Overrides: `color=`, `roughness=`, `metallic=`, `alpha=`, `clearcoat=`, `sheen=`, `sheen_color=`, `transmission=`, `ior=`, `thickness=`, `attenuation_color=`, `attenuation_distance=`, `anisotropy=`, `specular=`, `emissive=`.

- Plastics: `clear_plastic`, `frosted_plastic`, `tinted_plastic`, `glossy_plastic`, `matte_plastic`, `rubber`, `silicone`, `car_paint`
- Glass and liquids: `glass`, `frosted_glass`, `tinted_glass`, `water`, `ice`
- Metals: `chrome`, `polished_steel`, `brushed_steel`, `aluminium`, `anodized_aluminium`, `gold`, `copper`, `brass`, `bronze`, `iron`
- Ceramics and stone: `ceramic_glazed`, `porcelain`, `terracotta`, `concrete`, `marble_polished`
- Wood and paper: `wood_varnished`, `wood_raw`, `paper`, `cardboard`
- Fabrics: `cotton`, `denim`, `velvet`, `silk`, `leather`
- Organic: `skin`, `wax`, `jade`

An unknown name is an error that lists the presets. `mat("name", ...)` still takes free names unless the name is a preset.

### Organic skin
```viczx-sculpt
body = limb([(0,0.25,0.55,0.34), (0,-0.05,0.85,0.30), (0,-0.22,1.12,0.20)], k=0.1)
head = limb([(0,-0.30,1.38,0.24), (0,-0.62,1.28,0.08)])
_ear = limb([(0.14,-0.24,1.55,0.085), (0.22,-0.22,1.86,0.012)])
_skin = blend(body, head, _ear, mirror(_ear, x, union=false), k=0.09, res=96, tris=12000)
fox = _skin | paint("noise", colors=[(0.62,0.26,0.07),(0.93,0.55,0.2)], scale=0.14, stretch=(1,1,2.5), grain=0.5, bump=0.012)
del("body")
del("head")
```
`k` is the fillet radius where forms meet; `res` (16..220) is the detail along the longest side, so raise it if thin features vanish. Full creature: `examples/creature.sculta`.

### Textures
`paint(preset)` then override anything: `colors=[low,...,high]`, `scale` (feature size), `stretch=(x,y,z)`, `warp`, `grain`, `bump` (relief depth), `roughness`, `metallic`, `seed`, `res` (baked pixels), `faces="top"`. Swatches: `examples/textures.sculta`. Paint after positioning a part; textures travel to `.glb` and the PNG preview only (other formats get the average colour).

### Layered painting
Paint a base, then stack layers that only show where a mask covers the surface (like paint layers in a texture tool). Call `paint` first; `layer` errors otherwise.
```viczx-sculpt
_skin = blend(limb([(0,0.2,0.4,0.3),(0,-0.1,0.9,0.22)]), sphere(0.2, at=(0,-0.2,1.2)), k=0.1, res=72)
cat = _skin
  | paint("noise", colors=[(0.70,0.36,0.11), (0.88,0.52,0.22)], scale=0.22, grain=0.45)
  | layer("noise", colors=[(0.10,0.04,0.02), (0.55,0.25,0.08), (0.95,0.55,0.22)], scale=0.12, stretch=(4,0.35,4), mask=[("dir",(0,0,1)), ("noise",0.3)], opacity=0.9)
  | layer("solid", colors=[(0.97,0.95,0.92)], mask=[("dir",(0,-0.8,-0.4)), ("height",1.45,0.6)], soft=0.1)
  | layer("solid", colors=[(0.25,0.11,0.05)], mask="cavity", opacity=0.6)
```
Masks: `"up"`, `"down"`, `"side"`, `("dir",(x,y,z))`, `("height",lo,hi)`, `("sphere",(x,y,z),r)`, `("box",lo,hi)`, `"cavity"` (creases), `"edges"` (wear), `("noise",size)`. A list multiplies its masks, and a list may not start with a plain name. `soft=` sets edge width, `invert=true` flips. `layer("solid", colors=[c])` is a flat colour. Layers stack in order and bake into the `.glb` and the PNG. Example: `examples/painted_cat.sculta`.

Paint an existing model: `viczx-sculpt paint model.glb paint.sculta --out out.glb --render out.png --view iso`. The script lines use `model = model | paint(...) | layer(...)`. glTF nodes are named parts; a single-part file is `model`.

### Photo projection
`layer("image", image="photo.png", project=(dx,dy,dz), up=(0,0,1), center=, size=, soft=0.2, backfaces=false, mask=)` projects a PNG or JPEG onto the surface like a projector. `project` is the direction the projector points into the model (`(0,1,0)` projects from the -Y side, and the image appears upright and unmirrored when seen from there). `size` is the image width in model units (default: fits the part), and `soft` fades faces turned away from the projector. Blend projections from several sides with `dir` masks:
```viczx-sculpt-files
ball = sphere(0.9, segs=48, at=(2.8,0,0.9)) | paint("solid", colors=[(0.92,0.92,0.92)])
  | layer("image", image="examples/assets/projection_grid.png", project=(-1,0,0), up=(0,0,1), size=1.8, mask=("dir",(1,0,0)))
  | layer("image", image="examples/assets/projection_grid.png", project=(0,1,0), up=(0,0,1), size=1.8, mask=("dir",(0,-1,0)))
```
Paths resolve from the working directory (or use `--allow-import-dir`). `--uv-map out.png` writes the UV layout of every textured part (charts, outlines and part names), and `--bake-dir DIR` writes `<part>_basecolor.png`, `<part>_roughmetal.png` and `<part>_normal.png`. The projection is baked into the `.glb` like any layer. Full example: `examples/projection.sculta`.

### Texture expressions
Write any texture as a formula instead of picking a preset: `paint(expr="...")` or `layer(expr="...")` (a layer touches only the outputs it assigns). Statements are `name = expr`, separated by `;` or new lines; text takes `"` or `'`. Errors name the column and line, and are reported when the script runs.
- Inputs: `p` (model-space point), `n` (normal), `x y z` (parts of `p`), `curv` (signed curvature), `seed`, `pi`.
- Outputs: `color` (sRGB 0..1), `rough`, `metal`, `height` (model units, drives bump), `glow` (emissive, bakes an emissive map). An unset output keeps the base look (layers: passes through).
- Operators: `+ - * /`, unary `-`, `< >` (0 or 1), `.x .y .z`, parentheses. Scalars and vectors broadcast.
- Functions: `noise(v)`, `fbm(v,oct=4)`, `ridged(v,oct=4)`, `turb(v,oct=4)`, `cells(v)` (distance to nearest feature), `cells2(v)` (cracks, 0 on borders), `cellid(v)`, `warp(v,amount,scale)`, `mix(a,b,t)`, `smoothstep(a,b,t)`, `step(edge,t)`, `clamp(t,lo,hi)`, `abs sin cos tan fract floor sqrt`, `pow(a,b) min(a,b) max(a,b)`, `length dot normalize`, `rgb(r,g,b)` or `vec3(x,y,z)`, `hsv(h,s,v)`, `hex("#rrggbb")`, `ramp(t,c0,c1,...)` (even stops), `stripes(t,width)` (0/1 soft bands), `checker(v)`, `hexgrid(v)` (0 on hexagon edges, 1 at centres), `bricks(v,rows=4)` (1 on mortar), `hexgrid3(v,n)` and `bricks3(v,n,rows=4)` (same patterns blended over the x, y, z projections by normal `n`; use on curved surfaces), `angle("x"|"y"|"z")` (turns 0..1), `radius("x"|"y"|"z")`.
- Coordinates are model units: scale the point yourself (`fbm(p*3, 5)`). `hexgrid` and `bricks` read `x` and `y`, so on a sphere the pattern stretches near the z poles. Use `hexgrid3(p*6, n)` on curved surfaces.

Four verified recipes (rendered in `examples/texture_expressions.sculta`):
```viczx-sculpt
marble = sphere(0.5, segs=48, at=(0, 0, 0.5)) | paint(expr="v = fbm(p*3, 5); veins = pow(1 - abs(sin((p.x + 3*v)*4)), 3); color = mix(rgb(0.92,0.91,0.88), rgb(0.25,0.28,0.35), veins); rough = 0.15 + 0.2*v; height = veins*0.002")
scales = sphere(0.5, segs=48, at=(1.2, 0, 0.5)) | paint(expr="s = hexgrid3(p*7, n); tone = fbm(p*4, 3); color = mix(hex('#3d5a2a'), hex('#8fa860'), tone) * (0.55 + 0.45*s); rough = 0.45; height = smoothstep(0, 0.4, s)*0.01")
chipped = sphere(0.5, segs=48, at=(2.4, 0, 0.5)) | paint(expr="c = smoothstep(0.56, 0.58, fbm(p*10, 5) + 0.15*fbm(p*30, 2)); rust = fbm(p*5, 4); steel = mix(rgb(0.45,0.22,0.1), rgb(0.62,0.4,0.22), rust); red = mix(rgb(0.7,0.08,0.06), rgb(0.5,0.04,0.03), fbm(p*12, 3)); color = mix(red, steel, c); metal = c; rough = mix(0.35, 0.8, c); height = c*0.003")
lava = sphere(0.5, segs=48, at=(3.6, 0, 0.5)) | paint(expr="k = cells2(p*4 + fbm(p*2, 3)*0.6); crack = 1 - smoothstep(0, 0.12, k); color = mix(rgb(0.12,0.1,0.09), rgb(0.22,0.18,0.16), cellid(p*4)); glow = crack*rgb(1, 0.45, 0.08)*2.5; rough = 0.85; height = (1 - crack)*0.004")
```
Marble: veins from a sine of a noisy `x`. Scales: hex cells with tone variation and a rim bump. Chipped paint: noise threshold reveals rust (`metal` 1 where paint is gone). Lava: `cells2` cracks with `glow`. A 1024px bake of the chipped recipe takes about 1.4 s.

### Shaping anything
Pick the tool by the form, then add detail as geometry (not paint) when it must be felt or seen in silhouette:
- **Products and bodies with flat or squarish sides** (bottles, phones, soap, car bodies, shoe soles): `rings([(z, rx, ry[, n[, cx, cy]]), ...], n=2, segs=48, smooth=k, round_caps=, cap=)`. `n=2` is round, `n=4` rounded square, `n=8` near square, and a row may set its own `n`. Give few rows and `smooth=2..4` for a smooth body.
- **Round things** (vases, cups, bulbs, lamps): `revolve(smooth_profile([(r,z),...], segs=8), segs=64)`. Input points are kept exactly.
- **Organic blobs** (creatures, heads, rocks): `blend` or `limb` (see Organic skin).
- **Surface detail as real geometry** (knurls, bark, scales, embossed rings): `| displace(expr='height = ...', subdiv=2)`. The expression language is the texture one (`p`, `n`, `noise`, `angle("z")`, ...). Assign only `height`, in model units. Keep it small next to the mesh edge length: if faces fold, the call errors and asks for a lower height or more `subdiv`.
- **Grip grooves or ribs on a body of revolution**: `| ribs(n, depth, z0=, z1=, axis=z, width=0.5)`. A negative depth raises ribs. Radial refinement applies only to wall edges between `z0` and `z1`, so give the body at least 6 segments per rib, or a knurled cap will be too coarse.
- **Labels, logos, text on a curved body**: flat `text3d`/`extrude2d`/`box` in the x-y plane, then `| wrap(radius, axis=z)`. The arc runs along x, the axis along y, and +z points away from the axis, so a label stands proud of the surface. Then `stick()` seats any small parts.

Four tested examples (all watertight, `eval --strict`):
```
body = rings([(0,0.03,0.03,2), (0.1,0.035,0.035,2), (0.2,0.03,0.03,2)], segs=64, smooth=2)
bar = rings([(0,0.04,0.025,3), (0.03,0.04,0.025,3)], segs=96, round_caps=true, smooth=2)
vase = revolve(smooth_profile([(0.03,0), (0.05,0.1), (0.03,0.2)], segs=8), segs=64)
bottle = rings([(0,0.03,0.03,2.6), (0.1,0.03,0.03,2.6), (0.2,0.03,0.03,2.6)], segs=144, smooth=3) | ribs(24, 0.0015, z0=0.05, z1=0.15)
```
Also verified: `jar = revolve([(0.03,0),(0.03,0.1)], segs=96) | displace(expr="height = 0.0008 * noise(p * 60)", subdiv=2)` and `label = box(0.08, 0.03, 0.001) | wrap(0.03)`. Full examples: `examples/water_bottle.sculta` and `examples/shapes_showcase.sculta`.

### Architecture, scatter and people
```viczx-sculpt
wall(4, 3, 0.2, openings=[(0, 0, 0.9, 2.1), (1.2, 1.2, 0.6, 0.6)]) | mat("stone", color=(0.8,0.78,0.72))
```
- `column(r, h, flutes=0, base=true)`: round shaft on z=0, optional grooves and plinth.
- `arch(w, h, depth, thick)`: block with a square-then-round opening; piers are `thick` wide.
- `wall(w, h, t, openings=[(x, z, ow, oh), ...])`: `x` is the opening centre from the wall centre, `z` its sill height.
- `roof(w, d, h, style="gable"|"hip")`: closed roof on a `w` by `d` footprint, ridge along x.
- `scatter(item, on=ground, n=50, seed=1, align=true, scale_min=0.8, scale_max=1.2, mask="up")`: random copies on the target's area-weighted surface; returns one part of copies (not unioned). `mask` is "up", "side" or "any".
- `human(height=1.7, build="slim"|"average"|"heavy", pose="stand"|"sit"|"t")`: one smooth blended figure with head, nose, eye sockets, hands and feet.
- Stairs: use the existing `stairs(width, depth, height, steps)`.

### Rig and animate
```viczx-sculpt
arm = cyl(0.12, 1.2, segs=24, z0=0)
  | rig([("upper", (0,0,0), (0,0,0.6), ""), ("lower", (0,0,0.6), (0,0,1.2), "upper")])
  | anim("wave", fps=24, keys=[(0,"lower",0,0,0), (0.5,"lower",60,0,0), (1.0,"lower",0,0,0)])
```
Bones are `(name, head, tail, parent)`; weights are automatic, and a coarse mesh is sliced along the bones so it bends. `pose([...])` bakes a pose into the mesh for previews. Export `.glb` to keep the skin and animations.

### Leaves, paper, cloth
`plane(sx, sy)` and `sheet(rows, t=0)` are single-sided open surfaces: strict mode accepts them, and they export double-sided. They cannot be used in `add`/`cut`/`intersect`.

### Scene dressing
`camera(at=, look=, fov=)` and `light("sun"|"point"|"spot", at=, look=, color=, intensity=)` go into the scene `.glb` (intensity in Blender units: sun about 3, point about 500). Mark deliberate overlaps so lint stays useful: `allow("overlap", "rock_*", "ground")`; kinds are `overlap`, `gap`, `thin`, `shells`, `all`.

### More tools
`hull()` (collision shapes), `offset2d(pts, d)`, `gear(..., helix=20)`, `text3d("Hi", font="path.ttf")`, `.dxf` export, `--turntable 12`. Everything at once: `examples/features.sculta`.

### Animals
For cats and dogs use `creature()`, not hand-stacked primitives. It sculpts a proportioned sitting body, melts it into one skin, adds sharp ears and a face (eyes, pupils, glint, nose, whiskers) as separate materials, and paints a 3D coat.
```viczx-sculpt
cat = creature("cat", coat="orange_tabby", size=1)
kitten = creature("kitten", coat="tuxedo", size=1)
dog = creature("dog", coat="golden", size=1, rig=true)
```
- `size` scales a sitting adult in metres: at `size=1` a cat is about 0.47 m to the ear tips and a dog about 0.57 m. Kittens and puppies are 0.7 of that.
- `coat`: cat `orange_tabby grey_tabby black white tuxedo calico siamese`; dog `golden black brown dalmatian husky`. `colors=[main, light, dark]` overrides the palette.
- Fur: `cat_fur = cat | fur(length=0.016, count=2500)` makes an open tuft part (use `length=0.036` for dogs). Tufts keep off the eyes and nose.
- `rig=true` adds a spine, neck, head, tail and leg skeleton for `anim()`.
- Hand-built creatures need the same face rule: eyes, a dark pupil, one white glint and a nose each as their own material, placed with `stick(head, dir=(0,-1,0))`, never by guessed coordinates.

## 5. Verified Recipes

### Meshing Spur Gears (Single-Call Parametric Assembly)
```viczx-sculpt
units("mm")
m = 2.0
z1 = 12
z2 = 24
h = 8.0
cd = m * (z1 + z2) / 2

def ring(n, r, z=0) = [(r * cos(2 * pi * i / n), r * sin(2 * pi * i / n), z) for i in range(n)]

_hole = cyl(2.5, h + 4)
pinion = gear(z1, module=m, h=h, bore=3, z0=0)
  | mat("steel", color=(0.62, 0.68, 0.76), metallic=0.9, roughness=0.25)
wheel = gear(z2, module=m, h=h, bore=4, z0=0)
  | cut(_hole, at=ring(6, 13, h / 2))
  | rot(0, 0, 180 / z2)
  | move(cd, 0, 0)
  | mat("brass", color=(0.82, 0.66, 0.28), metallic=0.88, roughness=0.28)
```
Then render/export both gears together in one call — MCP: `export({ paths: ["gears.png", "gears.glb"], scene: true })`, or CLI: `viczx-sculpt eval --scene --out gears.glb --render gears.png gears.sculta`. `_hole` stays local and does not appear in the exported scene.

### Brushed-Steel 5-Hole Mounting Flange
```viczx-sculpt
flange = box(4, 2, 0.4)
  | mat("brushed_steel", color=(0.55, 0.68, 0.85), metallic=0.9, roughness=0.25)
  | cut(cyl(0.5, 1.0))
  | cut(cyl(0.25, 1.0), at=[(-1.4,-0.5,0), (-1.4,0.5,0), (1.4,-0.5,0), (1.4,0.5,0)])
section(flange, 0.0)
```

### Beveled Hollow Enclosure
```viczx-sculpt
enclosure = box(3.0, 2.0, 1.0, z0=0)
  | bevel(vertical, 0.2, segs=3)
  | shell(0.15, open_top=true)
  | mat("anodized_teal", color=(0.18, 0.56, 0.60), metallic=0.7, roughness=0.35)
```

### Helical Threaded Hex Bolt
```viczx-sculpt
_head = cyl(0.7, 0.4, segs=6, z0=0)
_shank = thread(0.32, 0.42, 0.16, 6) | align_z0(0.38)
bolt = _head | add(_shank)
  | mat("titanium", color=(0.74, 0.78, 0.84), metallic=0.92, roughness=0.22)
```

### Ceramic Mug (Shell + Arc Handle)
```viczx-sculpt
_body = cyl(0.5, 1.0, segs=32, z0=0) | shell(0.08, open_top=true)
_handle = arc_tube(center=(0.48, 0, 0.5), rx=0.26, rz=0.28, start=-85, end=85, r=0.065)
mug = _body | add(_handle)
  | mat("terracotta", color=(0.72, 0.36, 0.24), metallic=0.0, roughness=0.72)
```

---

## 6. Troubleshooting & Best Practices

- **Through-cuts:** Always make cutting cylinders/boxes taller than the target solid (e.g., cut a `0.4`-thick plate with a `1.0`-tall cylinder) to avoid grazing coplanar ambiguity.
- **Overlapping joins:** When joining two solids with `add()` (like a bolt head + thread or mug body + handle), overlap them slightly (`0.02` units) rather than kissing at an exact zero-thickness plane.
- **Bevel order:** Apply `bevel(vertical, w)` *before* `shell(t)` when hollowing an enclosure so inner and outer walls stay clean and uniform.
- **Batch multi-hole cuts:** Pass a coordinate list (or comprehension `[... for i in range(n)]`) to `cut(cyl(r, h), at=...)` instead of chaining separate `cut()` calls — it is faster and produces cleaner topology.
- **Keep scenes clean:** Prefix intermediate meshes with `_` (`_cut`, `_body`) so only final parts enter `scene.parts`, or remove stale parts with `del("name")`.
- **3D-print readiness:** Decide `render-only` vs. `print` upfront—for printable parts, start with `units("mm")`, use higher segment counts (`segs=64`) on measured bores/cylinders, and model functional mating faces/holes before aesthetic bevels.
- **Strict verification:** Never deliver a mesh that fails `--strict` (`WT=ok NM=0`). `eval(strict=true)` auto-rolls back failures cleanly; use `tx(action="undo")` if a valid edit needs reverting.
