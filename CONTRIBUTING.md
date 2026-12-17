# Contributing to viczx-sculpt

Thanks for helping! viczx-sculpt grows through two kinds of contribution, and both count equally:

- **Code:** new operations, shapes, materials, export formats, fixes and speed-ups.
- **Models and reports:** example scripts in `examples/`, recipes for `SKILL.md`, and
  ["doesn't look like the thing"](https://github.com/viczx1/viczx-sculpt/issues/new?template=looks_wrong.yml)
  reports. These are how the engine learns to make a cat look like a cat.

New here? Look for issues labelled
[`good first issue`](https://github.com/viczx1/viczx-sculpt/issues?q=is%3Aopen+label%3A%22good+first+issue%22).
Comment on one to claim it, and ask anything: there are no silly questions.

Writing your patch with an AI agent (Claude Code, Codex, Cursor...) is welcome. Point it at [`AGENTS.md`](AGENTS.md)
and [`SKILL.md`](SKILL.md), and please review and test what it writes before you open the pull request.

## Build and test

You need [Rust](https://rustup.rs) (stable). Then:

```bash
cargo build --release          # the viczx-sculpt and viczx-sculpt-mcp programs, in target/release/
cargo test --release           # core, language, CLI and MCP tests
cargo clippy --workspace --all-targets --all-features -- -D warnings   # CI fails on any warning
```

The optional add-ons (3D printing, CAD, HTTP server) are not built by default:
`cargo test --release -p viczx-sculpt-print -p viczx-sculpt-cad -p viczx-sculpt-server`.

To try a script: `target/release/viczx-sculpt eval --scene --render out.png --view quad examples/creature.sculta`,
then look at `out.png`.

## Where things live

- `crates/viczx-sculpt-core`: the geometry engine: meshes, booleans, blending (`blend.rs`), creatures
  (`creature.rs`), shaping (`shaping.rs`), textures (`texture.rs`, `texexpr.rs`), materials (`materials.rs`), rigging
  (`rig.rs`), the preview renderer and the importers and exporters.
- `crates/viczx-sculpt-lang`: the script language: parser and evaluator (`pipeline.rs`) and the `spec` text (`lib.rs`).
- `crates/viczx-sculpt-cli`, `crates/viczx-sculpt-mcp`, `crates/viczx-sculpt-wasm`: the command line, the MCP server for
  AI agents, and the WebAssembly build.
- `crates/viczx-sculpt-print`, `crates/viczx-sculpt-cad`, `crates/viczx-sculpt-server`: optional add-ons.
- `examples/`: runnable scripts, each one a showcase and a test.

Adding a script function or operation: the pattern is the same everywhere in `pipeline.rs` (a primitive is a match arm
in `eval_call_inner`; a `| op()` is an arm in `apply_pipe_op_inner`, plus entries in the argument tables). Add one line
to the `spec` text in `crates/viczx-sculpt-lang/src/lib.rs`, a test, and if it's something agents should use, a short
recipe in `SKILL.md` (the npm test runs every recipe there).

## Rules that keep the project healthy

1. **Watertight by default.** Strict mode must reject open, non-manifold, inside-out or NaN results and roll back.
   Single-sided surfaces are the explicit exception (`plane()`, `sheet(t=0)`).
2. **Small and dependency-light.** The core is pure Rust with few dependencies. Ask in an issue before adding one.
3. **Looks are tested by eye.** A change that affects how models look needs before/after renders in the pull request.
4. **Deterministic.** The same script gives byte-identical output; randomness comes from seeds.

## Sending a change

- **Small fix or improvement:** open a pull request with a test.
- **Bigger feature:** open an issue first so we agree on the shape, especially the script syntax, before you build it.
- By contributing you agree your work is licensed under `GPL-3.0-or-later` ([`LICENSE`](LICENSE)), like the rest of
  the project. Please follow the [code of conduct](CODE_OF_CONDUCT.md).
