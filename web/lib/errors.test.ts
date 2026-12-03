import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';
import { codes, parseRegistry, shown, unescape } from './errors';

test('every CodeInfo in the registry is a page', () => {
  const text = readFileSync(join(__dirname, '../../crates/cpl-diag/src/registry.rs'), 'utf8');
  const all = codes();
  expect(all.length).toBe([...text.matchAll(/^\s*code: Code\("[A-Z]\d{4}"\),$/gm)].length);
  expect(new Set(all.map((c) => c.code)).size).toBe(all.length);
  for (const c of all) expect(c.title && c.summary && c.mode, c.code).toBeTruthy();
  expect(shown().every((c) => /^[EWR]/.test(c.code))).toBe(true);
  expect(all.find((c) => c.code === 'E0001')?.trigger).toBe('if true:\n\tprint(1)\n');
});

test('string literals unescape as Rust reads them', () => {
  expect(unescape(String.raw`a\"b\\c\n\u{e9}`)).toBe('a"b\\c\né');
  expect(unescape('one \\\n    two')).toBe('one two');
  expect(() => unescape(String.raw`\q`)).toThrow(/unknown escape/);
  const info = 'CodeInfo {\n        code: Code("E9999"),\n        title: "T",\n        summary: "S",\n        explanation: "x }, y",\n        trigger: "",\n        fix: "",\n        mode: "check",\n        input: "",\n    },';
  expect(parseRegistry(info.replace('trigger: ""', 'trigger: include_str!("a.cp")'), (p) => `read ${p}`)[0].trigger).toBe('read a.cp');
  expect(parseRegistry(info)).toEqual([{ code: 'E9999', title: 'T', summary: 'S', explanation: 'x }, y', trigger: '', fix: '', mode: 'check', input: '' }]);
});
