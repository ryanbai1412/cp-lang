import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { contradictions, unknownCommands } from './facts-rules.mjs';

const facts = JSON.parse(readFileSync(new URL('../lib/facts.json', import.meta.url), 'utf8'));
const bad = (text) => contradictions(text, facts).map((c) => c.msg.split(' `')[0]);

describe('facts gate', () => {
  it('accepts the facts as stated', () => {
    expect(bad(`${facts.install.clone}\n${facts.install.source}   # builds cpl\ncpl ${facts.version}\nsaved to solution.tests/`)).toEqual([]);
  });
  it('rejects the install scripts and another cargo install', () => {
    expect(bad('curl -fsSL https://cp-lang.org/install.sh | sh')).toEqual(['install script (not served until distribution returns)']);
    expect(bad('cargo install --locked --git https://github.com/ryanbai1412/cp-lang cpl-cli')).toEqual(['cargo install of cpl']);
  });
  it('rejects a stale version string', () => {
    expect(bad('prints `cpl 0.3.0-dev+<commit>`')).toEqual(['version string', 'version string']);
    expect(bad('cpl 0.2.0+abc')).toEqual(['version string']);
  });
  it('rejects the old saved-case folder', () => {
    expect(bad('saved to solution.cp.tests/')).toEqual(['saved-case folder (cpl saves to <file>.tests/)']);
  });
});

it('prose naming a retired domain method is a contradiction', () => {
  expect(contradictions('convert with `v.to_idx` or `V.from_idx(i)`', facts).length).toBe(2);
  expect(contradictions('convert with `v.ord` or `V.try_at(i)`', facts)).toEqual([]);
});

it('checks command examples against CLI help without treating prose as commands', () => {
  const examples = 'Install cpl locally. Run `cpl check a.cp` or `cpl build a.cp`.\n  cpl lint a.cp\n<code>cpl --help</code>';
  expect(unknownCommands(examples, [{ name: 'check' }])).toEqual([
    { line: 1, msg: 'unknown command: cpl build' },
    { line: 2, msg: 'unknown command: cpl lint' },
  ]);
});
