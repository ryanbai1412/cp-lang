// site/R6 (handbook/guidelines/site-checklist.md): the browser editor is the
// language server. The editor (components/editor/) asks for exactly the
// release-1 methods of plan/next/design/editor/lsp.md §7, and the browser
// build of the server answers each. A designed method the server does not
// serve yet is an `lsp: <method>` item of an unexpired tests/debt.toml row;
// once served it must leave the row, so the row only shrinks.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';

const repo = join(__dirname, '../..');
const dist = join(repo, 'dist/wasm');
const dir = join(__dirname, '../components/editor');
const editor = readdirSync(dir)
  .filter((f) => f.endsWith('.ts') && !f.endsWith('.test.ts'))
  .map((f) => readFileSync(join(dir, f), 'utf8'))
  .join('\n');
const asked = [...new Set([...editor.matchAll(/"((?:textDocument|workspace|callHierarchy)\/[\w/]+)"/g)].map((m) => m[1]))].sort();

const lspMd = readFileSync(join(repo, 'plan/next/design/editor/lsp.md'), 'utf8');
const section7 = lspMd.slice(lspMd.indexOf('\n## 7.'), lspMd.indexOf('\n## 8.'));
const release1 = section7
  .split('\n')
  .filter((l) => l.startsWith('| `'))
  .flatMap((l) => [...l.split('|')[1].matchAll(/`([\w/]+)`/g)].map((m) => m[1]))
  .filter((m) => !m.startsWith('cpl/'))
  .map((m) => `textDocument/${m}`)
  .sort();

const owed = [...readFileSync(join(repo, 'tests/debt.toml'), 'utf8').matchAll(/^items? = "(.*)"$/gm)]
  .flatMap(([, v]) => v.split(';').map((i) => i.trim()))
  .filter((i) => i.startsWith('lsp: '))
  .map((i) => i.slice('lsp: '.length))
  .sort();

const drain = (cpl: { idle(): boolean; tick(): object[] }) => {
  const out: object[] = [];
  while (!cpl.idle()) out.push(...cpl.tick());
  return out;
};

test('the editor asks for the release-1 methods of lsp.md §7, no others', () => {
  expect(release1.length).toBeGreaterThan(10);
  expect(asked).toEqual(release1);
});

test('the browser server answers every release-1 method but the owed ones', async () => {
  expect(existsSync(join(dist, 'cpl.wasm')), 'build the browser compiler first: scripts/build-wasm.sh').toBe(true);
  const { load } = await import(/* @vite-ignore */ join(dist, 'cpl.js'));
  const cpl = await load(readFileSync(join(dist, 'cpl.wasm')));
  cpl.handle({ jsonrpc: '2.0', id: 0, method: 'initialize', params: {} });
  cpl.handle({ jsonrpc: '2.0', method: 'initialized', params: {} });
  const uri = 'file:///parity.cp';
  const text = 'fn twice(n: Int) -> Int:\n    n * 2\nprint(twice(3))\n';
  cpl.handle({ jsonrpc: '2.0', method: 'textDocument/didOpen', params: { textDocument: { uri, languageId: 'cp', version: 1, text } } });
  const position = { line: 2, character: 7 };
  const range = { start: { line: 0, character: 0 }, end: position };
  const unknown = release1.filter((method, id) => {
    const params = { textDocument: { uri }, position, range, newName: 'thrice', options: { tabSize: 4, insertSpaces: true }, context: { diagnostics: [], includeDeclaration: true } };
    const replies = [...cpl.handle({ jsonrpc: '2.0', id: id + 1, method, params }), ...drain(cpl)] as { id?: number; error?: { code: number } }[];
    return replies.find((r) => r.id === id + 1)?.error?.code === -32601;
  });
  expect(unknown, 'unserved release-1 methods are exactly the `lsp:` items of tests/debt.toml').toEqual(owed);
}, 30_000);
