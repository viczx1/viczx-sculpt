# viczx-sculpt Documentation

viczx-sculpt (`v0.4.6`) is a headless, pure-Rust 3D polyhedral modeling engine built for AI agents, edge runtimes, CI pipelines, and developers. It runs through a native CLI (`viczx-sculpt`), a zero-dependency universal npm WASM package (`viczx-sculpt` for Node.js, Cloudflare Workers, Edge, and browsers), an MCP stdio server (`viczx-sculpt-mcp` / `viczx-sculpt-mcp`), an opt-in HTTP microservice (`viczx-sculpt-server`), and an offline Python sandbox kit (`sandbox/viczx_sculpt.py`).

```mermaid
flowchart LR
  subgraph Callers
    A["AI Agent (MCP / CLI)"]
    B["JS / Edge / Browser App"]
    C["HTTP Client / Sandbox"]
  end
  subgraph Surfaces["Runtime Surfaces"]
    S1["viczx-sculpt-cli / viczx-sculpt-mcp"]
    S2["viczx-sculpt (WASM / workerd / edge)"]
    S3["viczx-sculpt-server (HTTP / scratch)"]
  end
  subgraph Core["Shared Pure-Rust Core"]
    L["viczx-sculpt-lang (Pipe / DSL / GBNF)"]
    K["viczx-sculpt-core (f64 PolyMesh + CoW + Invariants)"]
  end
  subgraph Outputs["Verified Artifacts"]
    O1["GLB / STEP / 3MF / STL / OBJ"]
    O2["4-View PNG / 3-View SVG"]
  end
  A --> S1
  A --> S2
  B --> S2
  C --> S3
  S1 --> L
  S2 --> L
  S3 --> L
  L --> K
  K --> O1
  K --> O2
```

## Choose a starting point

| If you want to... | Start here |
| --- | --- |
| Let a coding agent install and verify viczx-sculpt for you | [Agent-driven setup runbook (`docs/agent-setup.md`)](agent-setup.md) |
| Build and verify your first 3D part from scratch | [Tutorial: Build your first watertight part](tutorials/first-part.md) |
| Connect Claude Code, Cursor, Codex, ChatGPT VM, or a local LLM | [How to connect AI agents (MCP, CLI, GBNF, and Sandboxes)](how-to/connect-ai-agents.md) |
| Embed `viczx-sculpt` in Node.js, Cloudflare Workers, Edge, or browsers | [How to embed viczx-sculpt in JS, Edge, and Browsers](how-to/embed-wasm-js.md) |
| Deploy to AWS, Cloudflare, Docker, `boat.dev`, or air-gapped VMs | [How to deploy viczx-sculpt (HTTP, Docker, Cloud, and Sandboxes)](how-to/deploy-http-server.md) |
| Model in millimeters/inches or clean up existing meshes | [How to work with units and process existing meshes](how-to/units-and-mesh-processing.md) |
| Look up CLI flags, exit codes, and native vs WASM parity | [Reference: CLI (viczx-sculpt and viczx-sculpt)](reference/cli.md) |
| Look up `viczx-sculpt-Pipe`, `viczx-sculpt-DSL`, spec topics, and formats | [Reference: Language, units, and formats](reference/language-and-formats.md) |
| Look up MCP tool schemas, JS/TS/Edge API, and HTTP endpoints | [Reference: MCP, JS/TS, and HTTP APIs](reference/apis.md) |
| Understand why viczx-sculpt uses polyhedral invariants and strict budgets | [Explanation: Why viczx-sculpt exists](explanation/why-viczx-sculpt.md) |
| Understand the 6-crate workspace and transactional kernel | [Explanation: Architecture](explanation/architecture.md) |

## Agent entry points

These root files are packaged inside the `viczx-sculpt` npm tarball and tuned for coding agents:

- [`docs/agent-setup.md`](agent-setup.md): Self-contained interactive setup runbook for coding agents (with truncation guard and per-step checks).
- [`SKILL.md`](../SKILL.md): Drop-in agent skill with eleven smoke-tested `viczx-sculpt-Pipe` recipes.
- [`AGENTS.md`](../AGENTS.md): Compact agent workflow rules and CLI/MCP invocation guide.
- [`llms.txt`](../llms.txt): Self-contained machine-readable language cheat sheet and repository index.
- [`grammar/viczx_sculpt_pipe.gbnf`](../grammar/viczx_sculpt_pipe.gbnf): Formal GBNF grammar for constrained local-LLM decoding.

## Contributor docs and blueprints

- [`CONTRIBUTING.md`](../CONTRIBUTING.md): Hard budgets for binary size, MCP tokens, strict manifoldness, and opt-in crates.
- [`ROADMAP.md`](../ROADMAP.md): Project roadmap and milestone status.
- [`contribute/README.md`](../contribute/README.md): Design blueprints for planned opt-in addons (`viczx-sculpt-print`, `viczx-sculpt-ue`, craftsmanship, retopology feasibility).

## Archived benchmark and engineering reports

Historical phase reports and verification records remain at their original paths:

- [Extended Benchmark Report (12 models across 10 labs)](EXTENDED_BENCHMARK_REPORT.md)
- [Independent Automated Verification Report](VERIFICATION_REPORT.md)
- [Phase 1.1: Blender 5.3 Architecture Audit](PHASE1_ARCHITECTURE_AUDIT.md)
- [Phase 1.2: Headless Blender Baseline Report](PHASE1_BASELINE_REPORT.md)
- [Phase 2.4: Command Language Ablation](PHASE2_LANGUAGE_ABLATION.md)
- [Autoresearch Hill-Climb Log](AUTORESEARCH_HILLCLIMB.md)
- [Interactive HTML Showcase (`docs/showcase.html`)](showcase.html)
