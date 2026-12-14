/**
 * viczx-sculpt-3d/workerd — Zero-boilerplate Cloudflare Workers entrypoint.
 *
 * Selected automatically via the `workerd` export condition in package.json.
 * Statically imports `../wasm/viczx-sculpt.wasm` (matching Wrangler's default `.wasm`
 * CompiledWasm bundling rule) so `evalPipe`, `exportMesh`, `renderPng`,
 * `drawSvg`, `getSpec`, and `loadViczxSculpt()` work with zero setup.
 */

import viczxSculptWasm from "../wasm/viczx-sculpt.wasm";
import { _setDefaultWasmModule } from "./edge.mjs";

_setDefaultWasmModule(viczxSculptWasm);

export {
  ViczxSculptEngine,
  ViczxSculptSession,
  loadViczxSculpt,
  evalPipe,
  exportMesh,
  renderPng,
  drawSvg,
  getSpec,
  getSpecTopic,
} from "./edge.mjs";
