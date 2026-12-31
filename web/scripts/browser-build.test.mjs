import { expect, test } from 'vitest';
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { files, staleReason, verifyCopy } from './browser-build.mjs';

test('a browser build is used only when it says it was built from this tree', () => {
  expect(staleReason({ missing: undefined, stamp: 'k1', key: 'k1' })).toBeNull();
  expect(staleReason({ missing: undefined, stamp: 'k0', key: 'k1' })).toMatch(/other sources/);
  expect(staleReason({ missing: undefined, stamp: null, key: 'k1' })).toMatch(/does not say/);
  expect(staleReason({ missing: 'cpl.wasm', stamp: 'k1', key: 'k1' })).toMatch(/cpl.wasm is missing/);
});

test('an inventory-only edit invalidates the browser compiler, even before staging', () => {
  const cwd = mkdtempSync(join(tmpdir(), 'wasm-key-'));
  try {
    const script = join(cwd, 'scripts/build-wasm.sh');
    mkdirSync(join(cwd, 'scripts'));
    cpSync(new URL('../../scripts/build-wasm.sh', import.meta.url), script);
    for (const file of ['crates/lib.rs', 'std/m.cp', 'spec/lib/inventory.md', '.cargo/config.toml', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml']) {
      mkdirSync(join(cwd, file, '..'), { recursive: true });
      writeFileSync(join(cwd, file), 'initial');
    }
    const key = () => execFileSync(script, ['--source'], { cwd, encoding: 'utf8' });
    const before = key();
    writeFileSync(join(cwd, 'spec/lib/inventory.md'), 'new alias');
    expect(key()).not.toBe(before);
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
});

test('the site must ship the compiler and worker bytes the gate tested', () => {
  const built = mkdtempSync(join(tmpdir(), 'wasm-copy-'));
  const published = join(built, 'public');
  try {
    mkdirSync(published);
    for (const file of files) {
      writeFileSync(join(built, file), file);
      writeFileSync(join(published, file), file);
    }
    verifyCopy(built, published);
    writeFileSync(join(built, 'cpl.wasm'), 'rebuilt');
    expect(() => verifyCopy(built, published)).toThrow(/cpl.wasm differs/);
  } finally {
    rmSync(built, { recursive: true, force: true });
  }
});
