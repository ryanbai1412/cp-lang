// crates/cpl-wasm/js/cpl.worker.js: one compiler instance serves every message, in order, even
// those that come while `cpl.wasm` is still loading.
import { expect, test, vi } from 'vitest';

let loads = 0;
let finishLoad: () => void = () => {};

vi.mock('../../crates/cpl-wasm/js/cpl.js', () => ({
  CplError: class extends Error {},
  load: () => {
    const instance = ++loads;
    return new Promise((resolve) => {
      finishLoad = () =>
        resolve({
          handle: (m: { id?: number }) => (m.id === undefined ? [] : [{ id: m.id, instance }]),
          idle: () => true,
          tick: () => [],
        });
    });
  },
  runHere: vi.fn(),
}));

const turn = () => new Promise((r) => setTimeout(r, 0));

test('messages that come while cpl.wasm loads wait for the one instance', async () => {
  const posted: { messages?: { id: number; instance: number }[]; wantWasm?: boolean }[] = [];
  const self = { postMessage: (m: (typeof posted)[number]) => posted.push(m), onmessage: null as null | ((e: { data: object }) => void) };
  vi.stubGlobal('self', self);
  await import('../../crates/cpl-wasm/js/cpl.worker.js');
  const send = (lsp: object) => self.onmessage!({ data: { lsp } });

  send({ id: 1, method: 'initialize' });
  await turn();
  send({ id: 2, method: 'textDocument/signatureHelp' });
  await turn();
  send({ id: 3, method: 'textDocument/documentHighlight' });
  await turn();
  expect(posted.filter((p) => p.wantWasm)).toHaveLength(1);
  self.onmessage!({ data: { wasm: {} } });
  await turn();
  finishLoad();
  for (let i = 0; i < 5; i++) await turn();

  expect(loads).toBe(1);
  expect(posted.flatMap((p) => p.messages ?? [])).toEqual([
    { id: 1, instance: 1 },
    { id: 2, instance: 1 },
    { id: 3, instance: 1 },
  ]);
});
