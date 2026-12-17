# Good first issues (ready to post)

Each block below is one GitHub issue: copy the title and body, and add the labels `good first issue` plus the one
listed. Create the labels once under Issues → Labels: `good first issue`, `help wanted`, `examples`, `materials`,
`renderer`, `docs`, `language`.

---

### 1. Make metals look like metal in the preview renderer
Labels: `renderer`, `help wanted`

The built-in PNG preview has nothing to reflect, so gold, copper and brass presets render as muddy olive-brown (see
`examples/materials.sculta`). The `.glb` is correct; only the preview is wrong.

Idea: in `crates/viczx-sculpt-core/src/render.rs`, add a cheap fake environment for metallic surfaces: blend the base
colour with a simple sky/ground gradient sampled along the reflected view direction, tinted by the metal's colour.

Done when: `examples/materials.sculta` shows recognisably gold, copper, brass and chrome balls, and the existing render
tests pass. Please attach before/after renders.

---

### 2. Add a `standing` pose to `creature()`
Labels: `examples`

`creature("cat")` and `creature("dog")` only sit (`crates/viczx-sculpt-core/src/creature.rs`). A standing pose has the
body horizontal and four straight legs under it.

Done when: `creature("dog", pose="standing")` reads as a standing dog from the side and front, with a test in
`crates/viczx-sculpt-lang/tests/creatures.rs` and renders in the pull request.

---

### 3. New example: a coffee mug with steam
Labels: `examples`

Write `examples/coffee_mug.sculta`: a ceramic mug (`smooth_profile` + `revolve` + `shell`), a handle (`limb` or
`arc_tube` blended in), coffee inside (`material("water")` tinted dark brown), and wisps of steam (translucent
`limb` chains). Use `material("ceramic_glazed")`.

Done when: it renders clearly as a mug of coffee, and the picture is attached.

---

### 4. New example: a wooden chair
Labels: `examples`

Write `examples/chair.sculta` using box, bevel, `rings()` for turned legs, and `paint("wood")` with the grain along
each part (`stretch=`). Aim for a recognisable dining chair with a slatted back.

---

### 5. `bricks` and `hexgrid` texture functions stretch on curved surfaces
Labels: `materials`

In texture expressions (`crates/viczx-sculpt-core/src/texexpr.rs`), `hexgrid(v)` and `bricks(v)` read only x and y, so
on a sphere the pattern smears near the poles. Add a triplanar variant (blend three projections by the normal), for
example `hexgrid3(p, n)`.

Done when: reptile scales on a sphere look even all over, with a test and a render.

---

### 6. `--camera` works on `render` but not on `eval`
Labels: `language`

`viczx-sculpt render --camera cam.json` works, but `viczx-sculpt eval --camera cam.json --render out.png` says
"unknown flag", although `--help` lists `--camera` under general options. Make `eval` accept it too
(`crates/viczx-sculpt-cli/src/main.rs`), or make the help text say it's `render`-only.

---

### 7. Document every texture preset with a picture
Labels: `docs`

Make `docs/textures.md`: for each `paint()` preset and each `material()` preset, a small render and a one-line
description. Generate the pictures with a script so they can be rebuilt (`examples/textures.sculta` and
`examples/materials.sculta` are good starting points).

---

### 8. A picture gallery for `examples/`
Labels: `docs`, `examples`

Make `examples/README.md`: one small render per example script with its name, what it shows and the command that
renders it. Add a script (for example `scripts/render_examples.sh` or a small Python file) that regenerates every
picture, so the gallery stays current as the engine improves.

---

### 9. Turntable renders as an animated GIF or WebP
Labels: `renderer`, `help wanted`

`--turntable N` writes N separate PNGs. Add `--turntable-out spin.gif` that writes them as one looping animation, so
people can drop it straight into a README or post. Keep it dependency-light (a small GIF encoder is about 200 lines).

---

### 10. Recipes wanted: "make it look like the thing"
Labels: `examples`, `help wanted`

Pick any everyday object (lamp, sneaker, teapot, bicycle, plant pot, guitar...), model it with viczx-sculpt, and add it
to `examples/` with a render. Tell us in the pull request which tools helped and what was hard: that feedback decides
what gets built next.
