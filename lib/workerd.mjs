/**
 * viczx-sculpt-3d/workerd — Zero-boilerplate Cloudflare Workers entrypoint.
 *
 * Selected automatically via the `workerd` export condition in package.json.
 * Statically imports `../wasm/viczx-sculpt.wasm` (matching Wrangler's default `.wasm`
 * CompiledWasm bundling rule) so `evalPipe`, `exportMesh`, `renderPng`,
 * `drawSvg`, `getSpec`, and `loadviczx-sculpt()` work with zero setup.
 */

import viczx-sculptWasm from "../wasm/viczx-sculpt.wasm";
import { _setDefaultWasmModule } from "./edge.mjs";

_setDefaultWasmModule(viczx-sculptWasm);

export {
  ViczxSculptEngine,
  ViczxSculptSession,
  loadviczx-sculpt,
  evalPipe,
  exportMesh,
  renderPng,
  drawSvg,
  getSpec,
  getSpecTopic,
} from "./edge.mjs";
