// The LSP transcripts of tests/transcripts/ (its README gives their form) played under wasm
// (check lsp.wasm-agree): cpl.wasm's exports driven as crates/cpl-lsp/tests/transcripts.rs
// drives the server natively, each record compared with its `.out` byte for byte. The messages
// go in and come out as the module's own bytes, never parsed and printed again by JavaScript.
// Usage: node transcripts.mjs CPL_WASM
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '../../../tests/transcripts');
const module = await WebAssembly.compile(readFileSync(process.argv[2]));
const encoder = new TextEncoder();
const decoder = new TextDecoder();
// The build's version, the one part of a record that names the build (as transcripts.rs does).
const unversioned = (out) => out.replace(/("serverInfo":\{"name":"cpl","version":")[^"]*"/, '$1VERSION"');

async function record(text, runs) {
  const x = (await WebAssembly.instantiate(module, {})).exports;
  if (runs) x.cpl_allow_runs();
  const read = () => unversioned(decoder.decode(new Uint8Array(x.memory.buffer, x.cpl_output_ptr(), x.cpl_output_len())));
  let out = '';
  const drain = () => {
    while (x.cpl_idle() !== 1) {
      x.cpl_tick();
      out += `< ${read()}\n`;
    }
  };
  const lines = text.split('\n');
  if (lines.at(-1) === '') lines.pop();
  for (const line of lines) {
    if (line === '') drain();
    else if (!line.startsWith('//')) {
      const bytes = encoder.encode(line);
      // `cpl_input` may grow memory, so the buffer is read after it.
      const at = x.cpl_input(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
      x.cpl_handle();
      out += `> ${line}\n< ${read()}\n`;
    }
  }
  drain();
  return out;
}

let played = 0;
const failed = [];
for (const [worker, runs] of [['language', false], ['run', true]]) {
  const dir = join(root, worker);
  for (const name of readdirSync(dir).filter((f) => f.endsWith('.jsonl')).sort()) {
    const got = await record(readFileSync(join(dir, name), 'utf8'), runs).catch((e) => `trap: ${e.message}\n`);
    const want = readFileSync(join(dir, name.replace(/\.jsonl$/, '.out')), 'utf8');
    played += 1;
    if (got === want) continue;
    const [g, w] = [got.split('\n'), want.split('\n')];
    const at = g.findIndex((l, i) => l !== w[i]);
    failed.push(`${worker}/${name} line ${at + 1}:\n  wasm   ${g[at] ?? '(end)'}\n  native ${w[at] ?? '(end)'}`);
  }
}
if (played < 7) failed.push(`only ${played} transcripts`);
if (failed.length) {
  console.error(failed.join('\n'));
  process.exit(1);
}
console.log(`transcripts: ${played} sessions agree natively and under wasm`);
