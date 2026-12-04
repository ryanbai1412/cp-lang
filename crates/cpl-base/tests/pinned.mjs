// The pinned StableHasher numbers on wasm32 (std-artifact.md §5): each key numbers as it does
// natively (tests/pinned.rs).
// Usage: node pinned.mjs PINNED_WASM
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]));
const { pinned_len, pinned_got, pinned_want } = instance.exports;
const asU64 = (n) => BigInt.asUintN(64, n);
for (let i = 0; i < pinned_len(); i++) {
  assert.equal(asU64(pinned_got(i)).toString(16), asU64(pinned_want(i)).toString(16), `key ${i}`);
}
console.log(`pinned stable hashes on wasm32: ok (${pinned_len()} keys)`);
