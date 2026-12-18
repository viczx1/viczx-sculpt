# Set up viczx-sculpt for the person you work with

You are a coding agent with a shell, and the person is in this chat. viczx-sculpt is a pure-Rust (~5 MB) text-to-3D modelling engine: organic shapes, procedural textures, materials and rigging, with strict watertightness checks, a 4-tool MCP server and a zero-GPU preview renderer. Follow these steps in order, and run each **Check** before moving on.

**Check you have all of it.** This file has six numbered steps, and its last line is `End of setup file.` If you see fewer steps or no such line, you were given a summary or a truncated copy. Do not start. Fetch the exact file with `curl -fsSL https://raw.githubusercontent.com/viczx1/viczx-sculpt/main/docs/agent-setup.md` and read all of it.

## Rules for you

- Never modify shell profiles (`~/.zshrc`, `~/.bashrc`, `~/.profile`) or agent/IDE config files (`~/.claude.json`, `~/.cursor/mcp.json`, `~/.codex/config.toml`, etc.) without asking the person first and showing the exact change.
- Never silently install system toolchains (Homebrew, Node.js, Rust/Cargo). Check what is already installed first and ask before installing anything.
- Do not rely on `cd` persisting between shell calls; pass explicit paths or chain commands inside a single shell invocation.
- Never pass `--no-strict` or work around a failed invariant check to make a smoke test pass. On an error, stop that step and show the person the exact command output.
- Write smoke-test artifacts into `/tmp/viczx-sculpt-setup-check` rather than polluting the person's project directory, and clean them up when asked.
- If a step waits on the person (for example, restarting their MCP client), complete any independent steps first and list what is waiting in your final summary.

---

## 1. Ask the person, all at once

Ask these four questions together (some chat UIs cap multi-question prompts at four):

1. **Install mode:** download a ready-made release (Windows, macOS, or Linux, no toolchain needed) or build from source with Rust (any platform)?
2. **Integration:** MCP server (`viczx-sculpt-mcp` / `viczx-sculpt-mcp`), shell CLI (`viczx-sculpt` / `viczx-sculpt`), or both?
3. **Client configuration** (if using MCP or Agent Skills): Which client should be configured — Claude Code, Cursor, Codex, Antigravity, or print the config snippet only without editing files?
4. **Default model unit:** `mm` (recommended for 3D printing and mechanical CAD) or `m` (default for glTF / web / game engines)?

---

## 2. Check what is already installed

Run a non-mutating check for existing viczx-sculpt binaries and runtimes:

```sh
command -v viczx-sculpt && viczx-sculpt --version || true
command -v cargo && cargo --version || true
```

**Check:**
- If `viczx-sculpt` is already installed, report its version and path and ask whether to keep it or rebuild.
- For a **release download**, confirm the platform is Windows (x86_64), macOS (Apple Silicon or Intel), or Linux (x86_64). You can also build from source on any of these platforms.
- For a **source build**, confirm `cargo` and `git` are installed. If Cargo is missing, offer the release download or ask before installing Rust (`rustup`).

---

## 3. Install or build viczx-sculpt

### Path A — Release download (Windows, macOS, or Linux)

Ask the person where to put it (suggest `~/tools/viczx-sculpt`). Download the archive for their platform from
https://github.com/viczx1/viczx-sculpt/releases/latest (`viczx-sculpt-<version>-windows-x86_64.zip`,
`viczx-sculpt-<version>-macos-aarch64.tar.gz`, `viczx-sculpt-<version>-macos-x86_64.tar.gz`, or
`viczx-sculpt-<version>-linux-x86_64.tar.gz`), check it against the `.sha256` file next to it, and unpack it there.
It contains `viczx-sculpt`, `viczx-sculpt-mcp`, `SKILL.md` and `examples/`.

**Check:** `~/tools/viczx-sculpt/viczx-sculpt --version` prints `viczx-sculpt <version>`.

(An npm package for zero-install use is planned but not published yet: do not use `npx viczx-sculpt-3d`.)

### Path B — Native Rust release build (`viczx-sculpt` + `viczx-sculpt-mcp`)

Ask the person where to clone the repo (suggest `~/src/viczx-sculpt`). If that directory already exists, ask before touching or updating it.

```sh
git clone https://github.com/viczx1/viczx-sculpt.git ~/src/viczx-sculpt
cd ~/src/viczx-sculpt && cargo build --release
```

Record the absolute paths to both binaries (`~/src/viczx-sculpt/target/release/viczx-sculpt` and `~/src/viczx-sculpt/target/release/viczx-sculpt-mcp`) and use those full paths in all later steps unless the person asks to symlink them onto `PATH`.

**Check:**

```sh
~/src/viczx-sculpt/target/release/viczx-sculpt --version
~/src/viczx-sculpt/target/release/viczx-sculpt spec | head -n 3
```

Prints `viczx-sculpt <version>` and the `viczx-sculpt-Pipe` header.

---

## 4. Wire up the MCP server (if requested)

viczx-sculpt's MCP server exposes **4 tools** (`eval`, `inspect`, `tx`, `export`) in under 800 tokens.

Choose the command matching Step 3:
Use the absolute path of `viczx-sculpt-mcp` from Step 3 (Path A: inside the unpacked release; Path B:
`~/src/viczx-sculpt/target/release/viczx-sculpt-mcp`; on Windows add `.exe`).

Before editing any config file, show the exact snippet to the person and wait for approval:

- **Generic MCP JSON** (Cursor `.cursor/mcp.json` or `~/.cursor/mcp.json`, Antigravity, Windsurf, Claude Desktop):
  ```json
  {
    "mcpServers": {
      "viczx-sculpt": {
        "command": "/absolute/path/to/viczx-sculpt-mcp",
        "args": []
      }
    }
  }
  ```
- **Claude Code CLI** (ask before running):
  ```sh
  claude mcp add viczx-sculpt -- /absolute/path/to/viczx-sculpt-mcp
  ```
- **Codex (`~/.codex/config.toml`)** (ask before editing):
  ```toml
  [mcp_servers.viczx-sculpt]
  command = "/absolute/path/to/viczx-sculpt-mcp"
  args = []
  ```

**Check:** Probe the MCP stdio server directly without touching the person's IDE:

```sh
printf '%s\n%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' \
  | /absolute/path/to/viczx-sculpt-mcp
```

Confirm the second JSON line lists all 4 tools: `eval`, `inspect`, `tx`, and `export`. Tell the person if their MCP client needs a reload/restart to pick up the new server.

---

## 5. Install the Agent Skill (`SKILL.md`, optional)

viczx-sculpt ships a compact Agent Skill ([`SKILL.md`](https://raw.githubusercontent.com/viczx1/viczx-sculpt/main/SKILL.md)) with verified recipes and token-efficient modeling rules. Ask the person whether they want it installed:

- **Project-local:** `.agents/skills/viczx-sculpt/SKILL.md`
- **User-global:** `~/.agents/skills/viczx-sculpt/SKILL.md` (requires explicit approval since it is outside the workspace)

Install with:

```sh
mkdir -p .agents/skills/viczx-sculpt
curl -fsSL https://raw.githubusercontent.com/viczx1/viczx-sculpt/main/SKILL.md -o .agents/skills/viczx-sculpt/SKILL.md
```

(You may copy `SKILL.md` from the release folder or the source checkout instead of downloading it.)

**Check:** `head -n 5 .agents/skills/viczx-sculpt/SKILL.md` shows `name: viczx-sculpt`.

---

## 6. Run a verified end-to-end smoke test

Run a strict flanged-plate build, cross-section query, geometric feature compilation, GLB export, 4-view studio PNG render, and SVG blueprint into `/tmp/viczx-sculpt-setup-check`.

Substitute `<VICZX_SCULPT_CMD>` with the absolute path of the `viczx-sculpt` binary from Step 3. Use `units("mm")` if the person picked millimeters in Step 1 (scaling dimensions by 10x or keeping meters as below):

```sh
mkdir -p /tmp/viczx-sculpt-setup-check
<VICZX_SCULPT_CMD> eval --strict \
  --out /tmp/viczx-sculpt-setup-check/flange.glb \
  --render /tmp/viczx-sculpt-setup-check/flange.png \
  --draw /tmp/viczx-sculpt-setup-check/flange.svg <<'EOF'
flange = box(4, 2, 0.4)
  | mat("steel", color=(0.55, 0.68, 0.85), metallic=0.9, roughness=0.25)
  | cut(cyl(0.5, 1))
  | cut(cyl(0.25, 1), at=[(-1.4,-0.5,0), (-1.4,0.5,0), (1.4,-0.5,0), (1.4,0.5,0)])
section(flange, 0.0)
features(flange)
EOF
```

Also verify direct mesh feature inspection on the exported `.glb`:

```sh
<VICZX_SCULPT_CMD> inspect /tmp/viczx-sculpt-setup-check/flange.glb
```

**Check:**
1. Exit code is `0` and stdout contains `WT=ok`, `NM=0`, `B=0`, `g=5`, `loops=6`, `planes(6):`, and `cylinders(5):`.
2. `ls -lh /tmp/viczx-sculpt-setup-check/flange.{glb,png,svg}` shows three non-empty files.
3. Report to the person: installed mode/version, configured MCP/Skill paths, smoke-test verification results, and any remaining action waiting on them (such as reloading their IDE). Offer to delete `/tmp/viczx-sculpt-setup-check` once they have inspected the preview.

End of setup file.
