import assert from "node:assert/strict";
import { copyFile, cp, mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const root = await mkdtemp(join(tmpdir(), "viczx-sculpt-loader-retry-"));
try {
  await cp(new URL("../lib/", import.meta.url), join(root, "lib"), { recursive: true });
  const { loadviczx-sculpt } = await import(pathToFileURL(join(root, "lib", "index.mjs")));
  await assert.rejects(loadviczx-sculpt(), { code: "ENOENT" });
  await mkdir(join(root, "wasm"));
  await copyFile(new URL("../wasm/viczx-sculpt.wasm", import.meta.url), join(root, "wasm", "viczx-sculpt.wasm"));
  const [first, second] = await Promise.all([loadviczx-sculpt(), loadviczx-sculpt()]);
  assert.equal(first, second);
  assert.match(first.spec(), /viczx-sculpt-Pipe/);
} finally {
  await rm(root, { recursive: true, force: true });
}
