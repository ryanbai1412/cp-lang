// The toy section's payload on wasm32 (check libart.deterministic): encoded under
// `--cfg cpl_export`, it equals the natively pinned bytes and decodes back (examples/toy_wasm.rs).
// Usage: node toy.mjs TOY_WASM
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]));
assert.equal(instance.exports.toy_ok(), 0b111, 'bit 0 pinned payload, bit 1 reverse order, bit 2 decode');
console.log('toy section on wasm32: ok');
