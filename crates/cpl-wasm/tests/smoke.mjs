// The built cpl.wasm under Node: initialize, open a document with a type error, see it
// published, fix it, see the empty list (editor web.md 3). Usage: node smoke.mjs CPL_WASM
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), {});
const x = instance.exports;
const enc = new TextEncoder();
const dec = new TextDecoder();
const read = (ptr, len) => dec.decode(new Uint8Array(x.memory.buffer, ptr, len));
const out = () => JSON.parse(read(x.cpl_output_ptr(), x.cpl_output_len()));
const guarded = (f) => {
  try {
    return f();
  } catch (e) {
    throw new Error(`cpl.wasm trapped: ${read(x.cpl_panic_ptr(), x.cpl_panic_len()) || e.message}`);
  }
};
const send = (m) =>
  guarded(() => {
    const b = enc.encode(JSON.stringify(m));
    // `cpl_input` may grow memory, so the buffer is read after it.
    const at = x.cpl_input(b.length);
    new Uint8Array(x.memory.buffer, at, b.length).set(b);
    x.cpl_handle();
    return out();
  });
const drain = () =>
  guarded(() => {
    const all = [];
    while (!x.cpl_idle()) {
      x.cpl_tick();
      all.push(...out());
    }
    return all;
  });
const published = (msgs) => msgs.filter((m) => m.method === 'textDocument/publishDiagnostics').map((m) => m.params);

const [init] = send({ jsonrpc: '2.0', id: 1, method: 'initialize', params: {} });
assert.equal(init.result.capabilities.positionEncoding, 'utf-16');
send({ jsonrpc: '2.0', method: 'initialized', params: {} });
const doc = { uri: 'untitled:a', languageId: 'cpl', version: 1, text: '// 𝄞\nlet x: Int = "a"\nprint(x)\n' };
let t = performance.now();
send({ jsonrpc: '2.0', method: 'textDocument/didOpen', params: { textDocument: doc } });
const [first] = published(drain());
const cold = performance.now() - t;
assert.equal(first.version, 1);
assert.deepEqual(first.diagnostics.map((d) => [d.code, d.range.start.line, d.range.start.character]), [['E0302', 1, 13]]);
t = performance.now();
const range = { start: { line: 1, character: 13 }, end: { line: 1, character: 16 } };
send({ jsonrpc: '2.0', method: 'textDocument/didChange', params: { textDocument: { uri: doc.uri, version: 2 }, contentChanges: [{ range, text: '1' }] } });
const [fixed] = published(drain());
assert.deepEqual([fixed.version, fixed.diagnostics], [2, []]);
console.log(`cpl.wasm smoke: ok (cold ${Math.round(cold)} ms, edit ${Math.round(performance.now() - t)} ms)`);
