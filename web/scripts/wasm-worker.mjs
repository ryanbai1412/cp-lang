// A worker thread for web/scripts/gate.mjs's browser differential: compiles
// cpl.wasm and initializes one server (crates/cpl-wasm/js/cpl.js `Language`),
// then answers each { source, stdin } with its `cpl/run`, as the site runs it.
// The server outlives a program, so std is checked once a worker, not once a fence.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parentPort, workerData } from 'node:worker_threads';

const { load, CplError } = await import(pathToFileURL(join(workerData.dir, 'cpl.js')).href);
const lang = await load(await WebAssembly.compile(readFileSync(join(workerData.dir, 'cpl.wasm'))));
lang.allowRuns();
lang.handle({ jsonrpc: '2.0', id: 0, method: 'initialize', params: {} });
lang.handle({ jsonrpc: '2.0', method: 'initialized', params: {} });
let id = 0;

function run(source, stdin) {
  const uri = `untitled:run${++id}.cp`;
  lang.handle({ jsonrpc: '2.0', method: 'textDocument/didOpen', params: { textDocument: { uri, languageId: 'cpl', version: 1, text: source } } });
  lang.handle({ jsonrpc: '2.0', id, method: 'cpl/run', params: { textDocument: { uri }, stdin, limits: {} } });
  try {
    for (;;) {
      for (const m of lang.tick()) if (m.id === id) return m.result ?? Promise.reject(new CplError('panic', m.error.message));
      if (lang.idle()) throw new CplError('panic', 'cpl: the run was never answered');
    }
  } finally {
    lang.handle({ jsonrpc: '2.0', method: 'textDocument/didClose', params: { textDocument: { uri } } });
  }
}

parentPort.on('message', async ({ source, stdin }) => {
  try {
    const r = await run(source, stdin);
    if (r.kind !== 'ran') parentPort.postMessage({ error: `does not check: ${r.diagnostics.map((d) => `${d.code} ${d.message}`).join('; ')}` });
    else parentPort.postMessage({ stdout: r.stdout, ok: r.status === 'exit' && (r.exitCode ?? 0) === 0, limit: r.status === 'limit' ? r.limit : null });
  } catch (e) {
    parentPort.postMessage({ error: `${e.kind ?? 'error'}: ${e.message}` });
  }
});
