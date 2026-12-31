// The built cpl.wasm under Node through cpl.js (editor web.md 3): open a document with a type
// error, see it published, fix it, see the empty list; then run a program on stdin.
// Usage: node smoke.mjs CPL_WASM
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { buildHere, load, runHere } from '../js/cpl.js';

const bytes = readFileSync(process.argv[2]);
const wasm = await WebAssembly.compile(bytes);
assert.equal(WebAssembly.Module.customSections(wasm, 'name').length, 0, 'the site build should omit function names');
const lang = await load(wasm);
const drain = () => {
  const all = [];
  while (!lang.idle()) all.push(...lang.tick());
  return all;
};
const published = (msgs) => msgs.filter((m) => m.method === 'textDocument/publishDiagnostics').map((m) => m.params);

const [init] = lang.handle({ jsonrpc: '2.0', id: 1, method: 'initialize', params: {} });
assert.equal(init.result.capabilities.positionEncoding, 'utf-16');
lang.handle({ jsonrpc: '2.0', method: 'initialized', params: {} });
const doc = { uri: 'untitled:a', languageId: 'cpl', version: 1, text: '// 𝄞\nlet x: Int = "a"\nprint(x)\n' };
let t = performance.now();
lang.handle({ jsonrpc: '2.0', method: 'textDocument/didOpen', params: { textDocument: doc } });
const [first] = published(drain());
const cold = performance.now() - t;
assert.equal(first.version, 1);
assert.deepEqual(first.diagnostics.map((d) => [d.code, d.range.start.line, d.range.start.character]), [['E0302', 1, 13]]);
t = performance.now();
const range = { start: { line: 1, character: 13 }, end: { line: 1, character: 16 } };
lang.handle({ jsonrpc: '2.0', method: 'textDocument/didChange', params: { textDocument: { uri: doc.uri, version: 2 }, contentChanges: [{ range, text: '1' }] } });
const [fixed] = published(drain());
assert.deepEqual([fixed.version, fixed.diagnostics], [2, []]);
const edit = performance.now() - t;

// Nesting past the parser's cap (recovery.md R6) is one diagnostic, and the worker lives on.
for (const n of [1000, 100000]) {
  const uri = `untitled:deep${n}`;
  const text = `let x = ${'('.repeat(n)}1${')'.repeat(n)}\nprint(x + 1)\n`;
  lang.handle({ jsonrpc: '2.0', method: 'textDocument/didOpen', params: { textDocument: { uri, languageId: 'cpl', version: 1, text } } });
  const deep = published(drain()).find((p) => p.uri === uri);
  assert.deepEqual(deep.diagnostics.map((d) => d.code), ['E0113'], `${n} deep`);
  const hover = { textDocument: { uri }, position: { line: 1, character: 6 } };
  const answered = [...lang.handle({ jsonrpc: '2.0', id: 8, method: 'textDocument/hover', params: hover }), ...drain()];
  assert.ok(answered.some((m) => m.id === 8 && !m.error), `${n} deep: hover answers`);
}

const [refused] = lang.handle({ jsonrpc: '2.0', id: 7, method: 'cpl/run', params: { textDocument: { uri: doc.uri }, stdin: '' } });
assert.equal(refused.error.code, -32601, 'the language server runs no programs');

const ran = await runHere('let n: Int = read()\nprint(n * 2)\n', '21\n', {}, bytes);
assert.deepEqual([ran.kind, ran.status, ran.stdout], ['ran', 'exit', '42\n']);
const looped = await runHere('var i = 0\nwhile true:\n    i += 1\n', '', { steps: 100000 }, bytes);
assert.deepEqual([looped.status, looped.limit], ['limit', 'steps']);
const built = await buildHere('let n: Int = read()\nprint(n * 2)\n', bytes);
assert.deepEqual([built.kind, built.bytes], ['built', new TextEncoder().encode(built.cpp).length]);
assert.ok(built.cpp.includes('main('), 'the build answers C++');
assert.deepEqual([built.limit, built.fit], [32 * 1024, built.bytes > 32 * 1024 ? 'over' : built.bytes > 16 * 1024 ? 'warn' : 'fits'], 'the build answers the source limit and where it stands');
assert.equal(built.judge.name, 'generic', 'a file that names no judge is built for the generic one');
const title = `Compiled by CP Lang v${init.result.serverInfo.version} (https://cp-lang.org)`;
assert.ok(built.cpp.startsWith(`/*\n${title}\n\n`), 'the C++ names the editor compiler build');
assert.ok(built.cpp.includes('print(n * 2)'), 'the header includes the CP Lang source');
console.log(`cpl.wasm smoke: ok (cold ${Math.round(cold)} ms, edit ${Math.round(edit)} ms)`);
