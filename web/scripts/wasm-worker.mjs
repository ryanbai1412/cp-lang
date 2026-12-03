// A worker thread for web/scripts/gate.mjs's browser differential: compiles
// cpl.wasm once and answers each { source, stdin } with its `cpl/run`, as the
// site runs it (crates/cpl-wasm/js/cpl.js `runHere`).
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parentPort, workerData } from 'node:worker_threads';

const { runHere } = await import(pathToFileURL(join(workerData.dir, 'cpl.js')).href);
const wasm = await WebAssembly.compile(readFileSync(join(workerData.dir, 'cpl.wasm')));
parentPort.on('message', async ({ source, stdin }) => {
  try {
    const r = await runHere(source, stdin, {}, wasm);
    if (r.kind !== 'ran') parentPort.postMessage({ error: `does not check: ${r.diagnostics.map((d) => `${d.code} ${d.message}`).join('; ')}` });
    else parentPort.postMessage({ stdout: r.stdout, ok: r.status === 'exit' && (r.exitCode ?? 0) === 0, limit: r.status === 'limit' ? r.limit : null });
  } catch (e) {
    parentPort.postMessage({ error: `${e.kind ?? 'error'}: ${e.message}` });
  }
});
