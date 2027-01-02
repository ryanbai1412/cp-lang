// crates/cpl-wasm/js/cpl.worker.js: one compiler instance serves every message, in order, even
// those that come while `cpl.wasm` is still loading.
import { expect, test, vi } from 'vitest';

let loads = 0;
const handled: [number, string][] = [];
let finishLoad: () => void = () => {};

vi.mock('../../crates/cpl-wasm/js/cpl.js', () => ({
  CplError: class extends Error {},
  load: () => {
    const instance = ++loads;
    return new Promise((resolve) => {
      finishLoad = () =>
        resolve({
          handle: (m: { id?: number; method: string }) => (handled.push([instance, m.method]), m.id === undefined ? [] : [{ id: m.id, instance }]),
          idle: () => true,
          tick: () => [],
        });
    });
  },
  runner: vi.fn(),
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

test('a focused editor loads one instance before any keystroke, and typing meanwhile queues', async () => {
  vi.resetModules();
  loads = 0;
  handled.length = 0;
  const posted: { wantWasm?: boolean }[] = [];
  const self = { postMessage: (m: (typeof posted)[number]) => posted.push(m), onmessage: null as null | ((e: { data: object }) => void) };
  vi.stubGlobal('self', self);
  await import('../../crates/cpl-wasm/js/cpl.worker.js');
  const send = (lsp: object) => self.onmessage!({ data: { lsp } });

  // What focus sends: no request but `initialize`, so nothing waits on the check it starts.
  send({ id: 1, method: 'initialize' });
  send({ method: 'initialized' });
  send({ method: 'textDocument/didOpen' });
  await turn();
  send({ method: 'textDocument/didChange' });
  await turn();
  expect(posted.filter((p) => p.wantWasm)).toHaveLength(1);
  self.onmessage!({ data: { wasm: {} } });
  await turn();
  finishLoad();
  for (let i = 0; i < 5; i++) await turn();

  expect(loads).toBe(1);
  expect(handled).toEqual([
    [1, 'initialize'],
    [1, 'initialized'],
    [1, 'textDocument/didOpen'],
    [1, 'textDocument/didChange'],
  ]);
});

test('the worker announces execution only after startup and never announces warmup', async () => {
  vi.resetModules();
  const ready = Promise.withResolvers<unknown>();
  const { runner } = await import('../../crates/cpl-wasm/js/cpl.js');
  vi.mocked(runner).mockImplementationOnce(async () => await ready.promise as Awaited<ReturnType<typeof runner>>);
  const postMessage = vi.fn();
  const worker = { postMessage, onmessage: null as null | ((e: { data: object }) => void) };
  vi.stubGlobal('self', worker);
  await import('../../crates/cpl-wasm/js/cpl.worker.js');
  worker.onmessage!({ data: { warm: true } });
  worker.onmessage!({ data: { run: { source: 'x' } } });
  worker.onmessage!({ data: { build: { source: 'x' } } });
  await turn();
  expect(postMessage).not.toHaveBeenCalled();
  ready.resolve({ run: () => 'output', build: () => 'code' });
  await turn();
  expect(postMessage.mock.calls.map(([message]) => message)).toEqual([
    { phase: 'running' }, { ran: 'output' }, { phase: 'building' }, { built: 'code' },
  ]);
});
