# How to deploy viczx-sculpt (HTTP, Docker, Cloud, and Sandboxes)

Use this guide to run viczx-sculpt as a headless HTTP microservice (`viczx-sculpt-server`), deploy the `FROM scratch` container to cloud providers (AWS, Cloudflare Containers, Google Cloud Run, Fly.io), or package static Linux `musl` binaries for AWS Lambda and air-gapped sandboxes.

`viczx-sculpt-server` is excluded from Cargo's `default-members` so core CLI/MCP builds stay minimal. It disables host filesystem access (`allow_fs_import = false`), caps script size (`max_statements = 1024`), enforces a `16 MiB` body limit, and processes jobs across a bounded worker pool.

## Option A: Build and run `viczx-sculpt-server` natively with Cargo

Build with `--profile static-release` (full LTO, single codegen unit, stripped symbols) or `--release`:

```bash
cargo build --profile static-release -p viczx-sculpt-server
./target/static-release/viczx-sculpt-server --bind 127.0.0.1:8080 --workers 4
```

You can also configure bind address and worker count through environment variables:

```bash
VICZX_SCULPT_BIND=0.0.0.0:8080 VICZX_SCULPT_WORKERS=4 ./target/static-release/viczx-sculpt-server
```

Verify the server is live:

```bash
curl -s http://127.0.0.1:8080/health
```

Expected response:

```json
{"status":"ok","version":"0.4.6","workers":4}
```

## Option B: Deploy the `FROM scratch` Docker image (AWS, Cloudflare, Cloud Run, Fly.io)

The repository [`Dockerfile`](../../Dockerfile) builds static `musl` binaries (`viczx-sculpt-server` and `viczx-sculpt` using `--profile static-release`) and copies them into `FROM scratch` (`< 5 MB` final image) with `VICZX_SCULPT_BIND=0.0.0.0:8080` and port `8080` exposed:

```bash
docker build -t viczx-sculpt-server:0.4.6 .
docker run --rm -p 8080:8080 -e VICZX_SCULPT_WORKERS=4 viczx-sculpt-server:0.4.6
```

Because the container requires zero GPU and ~15 MB RAM, it deploys directly to **AWS ECS/Fargate/App Runner**, **Cloudflare Containers**, **Google Cloud Run**, **Azure Container Apps**, **Fly.io**, **Railway**, and **Render**.

## Option C: Static Linux binaries & offline sandboxes (AWS Lambda, ChatGPT VM)

GitHub Releases (`.github/workflows/server-release.yml`) publish static `+crt-static` Linux `musl` binaries for both **`x86_64`** and **`aarch64`** (AWS Lambda Graviton):

- `viczx-sculpt-linux-{x86_64,aarch64}-musl.tar.gz` — standalone `viczx-sculpt` CLI
- `viczx-sculpt-server-linux-{x86_64,aarch64}-musl.tar.gz` — standalone `viczx-sculpt-server` HTTP worker
- `viczx-sculpt-sandbox-linux-{x86_64,aarch64}.zip` — single-file offline kit (`viczx-sculpt` + [`sandbox/viczx-sculpt.py`](../../sandbox/viczx-sculpt.py) + `SKILL.md`)

For **AWS Lambda**:
- *Node.js runtime:* `npm install viczx-sculpt-3d` (architecture-independent WASM, fits a 128 MB Lambda).
- *Python runtime:* bundle `viczx-sculpt-sandbox-linux-{x86_64,aarch64}.zip` (or place `viczx-sculpt` in a Lambda Layer at `/opt/bin/viczx-sculpt`) and `import viczx-sculpt`.
- *Container / Custom runtime:* deploy `Dockerfile` with AWS Lambda Web Adapter (`AWS_LWA_PORT=8080`).

For **agent VMs (`boat.dev`, Modal, E2B, Daytona, Colab)**: run `npx -y viczx-sculpt-3d`, `cargo build --release`, or the static `musl` tarball directly.

## Evaluate a script and receive a binary mesh or render

Send `POST /v1/eval` with `format` set to `"glb"`, `"obj"`, `"stl"`, `"3mf"`, `"step"`, `"png"`, or `"svg"` to receive binary output plus `X-viczx-sculpt-*` invariant headers:

```bash
curl -sS -D - http://127.0.0.1:8080/v1/eval \
  -H 'Content-Type: application/json' \
  -d '{
    "code": "p = box(40, 20, 6) | cut(cyl(5, 10)) | bevel(vertical, 1.5)",
    "unit": "mm",
    "strict": true,
    "format": "glb"
  }' \
  -o bracket.glb
```

Inspect the response headers for geometry telemetry:

- `X-viczx-sculpt-Exec-Ms`: server-side execution time in milliseconds.
- `X-viczx-sculpt-Watertight`: `true` or `false`.
- `X-viczx-sculpt-NonManifold`: count of non-manifold edges.
- `X-viczx-sculpt-Verts` / `X-viczx-sculpt-Faces`: output vertex and face counts.

Set `"format": "json"` (the default) when you want `ok`, `elapsed_ms`, `text`, `parts`, `diff`, and `warnings`, or `"format": "text"` for plain-text observations.

## Pass external meshes safely without host disk access

Because `viczx-sculpt-server` sets `allow_fs_import = false`, `load("...")` only reads keys supplied in the request's `assets` base64 map:

```bash
MESH_B64=$(base64 < input.glb | tr -d '\n')
curl -sS http://127.0.0.1:8080/v1/eval \
  -H 'Content-Type: application/json' \
  -d "{
    \"code\": \"p = load(\\\"input.glb\\\") | decimate(ratio=0.5)\",
    \"format\": \"glb\",
    \"assets\": { \"input.glb\": \"$MESH_B64\" }
  }" \
  -o lod.glb
```

For single-asset cleanup without writing a script, call `POST /v1/process`:

```bash
curl -sS http://127.0.0.1:8080/v1/process \
  -H 'Content-Type: application/json' \
  -d "{
    \"asset_base64\": \"$MESH_B64\",
    \"input_format\": \"glb\",
    \"output_format\": \"glb\",
    \"yup\": true,
    \"center_z0\": true,
    \"decimate\": 0.5
  }" \
  -o cleaned.glb
```

## Handle concurrency and backpressure in production

- Worker count defaults to `available_parallelism().clamp(1, 8)` and can be tuned up to `64` via `--workers` or `VICZX_SCULPT_WORKERS`.
- The request queue is bounded to `workers * 8` pending jobs. When saturated, `viczx-sculpt-server` immediately returns `503 Service Unavailable` with JSON error `"worker queue saturated"` so an upstream load balancer can shed load or retry.
- Do not send `Transfer-Encoding: chunked` requests; `viczx-sculpt-server` requires `Content-Length` and returns `501 Not Implemented` for chunked bodies.
- Place `viczx-sculpt-server` behind a TLS-terminating reverse proxy (such as Caddy, nginx, or Envoy) when exposing it beyond loopback.

## Related references

- [Reference: MCP, JS/TS, and HTTP APIs](../reference/apis.md)
- [Explanation: Architecture](../explanation/architecture.md)
