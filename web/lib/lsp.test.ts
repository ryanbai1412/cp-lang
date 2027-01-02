import { pathToFileURL } from 'node:url';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { change, lineStarts, offset } from './lsp';

// A language worker that logs what it is sent, answers each request with its method, and lets a
// test push messages and panics as the real one does.
type Sent = { id?: number; method: string; params?: Record<string, any> };

class FakeWorker {
  sent: Sent[] = [];
  messages: ((ms: object[]) => void)[] = [];
  panic: ((message: string, failed: object | null, kind: string) => void)[] = [];
  terminated = false;
  /** Requests never answered: the server panics on them. */
  hold = new Set<string>();
  send(m: Sent) {
    this.sent.push(m);
    if (m.id === undefined || this.hold.has(m.method)) return;
    const result = m.method === 'initialize' ? { capabilities: { hoverProvider: true } } : m.method;
    queueMicrotask(() => this.push({ id: m.id, result }));
  }
  onMessages(f: (ms: object[]) => void) {
    this.messages.push(f);
  }
  onPanic(f: (message: string, failed: object | null, kind: string) => void) {
    this.panic.push(f);
  }
  terminate() {
    this.terminated = true;
  }
  push(m: object) {
    for (const f of this.messages) f([m]);
  }
  crash(failed: object | null, kind = 'panic') {
    for (const f of this.panic) f('boom', failed, kind);
  }
  log() {
    return this.sent.map((m) => m.method);
  }
}

let workers: FakeWorker[];

beforeEach(() => {
  vi.resetModules();
  workers = [];
  vi.stubGlobal('location', { origin: pathToFileURL(`${__dirname}/testing`).href });
  vi.stubGlobal('spawnFakeLanguage', () => {
    const w = new FakeWorker();
    workers.push(w);
    return w;
  });
});

afterEach(() => vi.unstubAllGlobals());

const settle = () => new Promise((r) => setTimeout(r, 0));
/** Settles until `done` holds: the connect handshake takes a varying number of turns. */
const until = async (done: () => boolean) => {
  for (let i = 0; i < 100 && !done(); i++) await settle();
  expect(done()).toBe(true);
};

describe('LSP client', () => {
  it('reopens the latest draft and releases pending requests on a compiler swap', async () => {
    const { LspDoc, reconnect } = await import('./lsp');
    let text = 'print(1)';
    const doc = new LspDoc(() => text);
    await doc.request('textDocument/hover', {});
    workers[0].hold.add('textDocument/definition');
    const outstanding = doc.request('textDocument/definition', {});
    await until(() => workers[0].log().includes('textDocument/definition'));
    text = 'print(2)';
    await reconnect();
    expect(await outstanding).toBeNull();
    expect(workers[0].terminated).toBe(true);
    expect(workers[1].log()).toEqual(['initialize', 'initialized', 'textDocument/didOpen']);
    expect(workers[1].sent.at(-1)?.params?.textDocument).toMatchObject({ uri: doc.uri, text });
    doc.close();
  });

  it('warms the run worker once, after diagnostics catch up to the first edit', async () => {
    const warm = vi.fn();
    vi.stubGlobal('fakeWarm', warm);
    const { LspDoc } = await import('./lsp');
    let text = 'print(1)';
    const doc = new LspDoc(() => text);
    await doc.request('textDocument/hover', {});
    text = 'prnt(1)';
    doc.sync();
    await until(() => workers[0].log().includes('textDocument/didChange'));
    const publish = (version: number) =>
      workers[0].push({ method: 'textDocument/publishDiagnostics', params: { uri: doc.uri, version, diagnostics: [] } });
    publish(1);
    await settle();
    expect(warm).not.toHaveBeenCalled();
    publish(2);
    publish(2);
    await settle();
    expect(warm).toHaveBeenCalledTimes(1);
  });

  it('runs on demand even when the language worker has not published diagnostics', async () => {
    const { LspDoc } = await import('./lsp');
    const { run } = await import('./cpl');
    const source = 'print(1)';
    const doc = new LspDoc(() => source);
    await doc.request('textDocument/hover', {});
    const result = { kind: 'ran', status: 'exit', exitCode: 0, stdout: '1\n' };
    vi.stubGlobal('fakeRun', () => ({ result: Promise.resolve(result), cancel: vi.fn() }));
    expect(await run(source)).toEqual(result);
  });

  it('initializes the server once, then opens a document before its first request', async () => {
    const { LspDoc } = await import('./lsp');
    const doc = new LspDoc(() => 'let x = 1');
    expect(await doc.request('textDocument/hover', {})).toBe('textDocument/hover');
    expect(await doc.request('textDocument/hover', {})).toBe('textDocument/hover');
    expect(workers).toHaveLength(1);
    expect(workers[0].log()).toEqual(['initialize', 'initialized', 'textDocument/didOpen', 'textDocument/hover', 'textDocument/hover']);
  });

  it('sends an edit as one incremental change in UTF-16 positions', async () => {
    const { LspDoc } = await import('./lsp');
    let text = '// 𝄞\nlet x = 1\n';
    const doc = new LspDoc(() => text);
    await doc.request('textDocument/hover', {});
    text = '// 𝄞\nlet x = 21\n';
    doc.sync();
    await settle();
    const c = workers[0].sent.at(-1)!;
    expect(c.method).toBe('textDocument/didChange');
    expect(c.params!.textDocument.version).toBe(2);
    expect(c.params!.contentChanges).toEqual([{ range: { start: { line: 1, character: 8 }, end: { line: 1, character: 8 } }, text: '2' }]);
  });

  it("doesn't start the compiler for a document only shown", async () => {
    const { LspDoc } = await import('./lsp');
    new LspDoc(() => 'print(1)').sync(false);
    await settle();
    expect(workers).toHaveLength(0);
  });

  it('starts the compiler once when a shown document is focused, queueing typing during the load', async () => {
    const { LspDoc } = await import('./lsp');
    let text = 'print(1)';
    const doc = new LspDoc(() => text);
    doc.sync(false);
    doc.sync();
    text = 'print(1)\nprnt(2)';
    doc.sync();
    await until(() => workers[0]?.log().includes('textDocument/didOpen'));
    text += '\n';
    doc.sync();
    await until(() => workers[0].log().includes('textDocument/didChange'));
    expect(workers).toHaveLength(1);
    expect(workers[0].log()).toEqual(['initialize', 'initialized', 'textDocument/didOpen', 'textDocument/didChange']);
    expect(workers[0].sent[2].params!.textDocument.text).toBe('print(1)\nprnt(2)');
  });

  it('places pushed diagnostics in the current text, moving an older push through later edits', async () => {
    const { LspDoc } = await import('./lsp');
    let text = 'let x: Int = "a"\n';
    const shown: { from: number; to: number }[][] = [];
    const doc = new LspDoc(() => text, (placed) => shown.push(placed.map(({ from, to }) => ({ from, to }))));
    await doc.request('textDocument/hover', {});
    text = `// note\n${text}`;
    doc.sync();
    await settle();
    const range = { start: { line: 0, character: 13 }, end: { line: 0, character: 16 } };
    const diagnostic = { range, severity: 1, code: 'E0302', source: 'cpl', message: 'mismatch' };
    workers[0].push({ method: 'textDocument/publishDiagnostics', params: { uri: doc.uri, version: 1, diagnostics: [diagnostic] } });
    expect(shown).toEqual([[{ from: 21, to: 24 }]]);
    expect(text.slice(21, 24)).toBe('"a"');
  });

  it('drops errors on replaced text and never matches a stale index to a current fix', async () => {
    const { LspDoc } = await import('./lsp');
    let text = 'print(bad)\nprint(other)';
    const show = vi.fn();
    const doc = new LspDoc(() => text, show);
    await doc.request('textDocument/hover', {});
    text = 'print(xs.max())\nprint(other)';
    doc.sync();
    await settle();
    const diagnostics = ['bad', 'other'].map((word, line) => ({
      range: { start: { line, character: 6 }, end: { line, character: 6 + word.length } },
      message: word, data: line,
    }));
    workers[0].push({ method: 'textDocument/publishDiagnostics', params: { uri: doc.uri, version: 1, diagnostics } });
    const placed = show.mock.calls[0][0];
    expect(placed).toHaveLength(1);
    expect(text.slice(placed[0].from, placed[0].to)).toBe('other');
    expect(placed[0].diagnostic.data).toBeUndefined();
  });

  it('replays every document on the fresh server after a panic, skipping the version that panicked', async () => {
    const { LspDoc } = await import('./lsp');
    const a = new LspDoc(() => 'let a = 1');
    const b = new LspDoc(() => 'let b = 2');
    await a.request('textDocument/hover', {});
    await b.request('textDocument/hover', {});
    const w = workers[0];
    w.hold.add('textDocument/completion');
    const pending = a.request('textDocument/completion', {});
    await settle();
    w.sent.length = 0;
    w.crash({ method: 'textDocument/completion', uri: a.uri, version: 1 });
    expect(await pending).toBeNull();
    expect(w.log()).toEqual(['initialize', 'initialized', 'cpl/skip', 'textDocument/didOpen', 'textDocument/didOpen']);
    expect(w.sent[2].params).toEqual({ textDocument: { uri: a.uri, version: 1 } });
    expect(w.sent[3].params!.textDocument.version).toBe(2);
  });

  it('stops restarting after three panics in a minute and says why', async () => {
    const { LspDoc, onBroken } = await import('./lsp');
    const said: string[] = [];
    onBroken((m) => said.push(m));
    const doc = new LspDoc(() => 'x');
    await doc.request('textDocument/hover', {});
    for (let i = 0; i < 3; i++) workers[0].crash(null);
    expect(said).toEqual(['boom']);
    expect(workers[0].terminated).toBe(true);
    await expect(doc.request('textDocument/hover', {})).rejects.toMatchObject({ kind: 'panic' });
  });

  it('spawns a new worker after the wasm did not load', async () => {
    const { LspDoc } = await import('./lsp');
    const cpl = await import('./cpl');
    const doc = new LspDoc(() => 'x');
    await doc.request('textDocument/hover', {});
    workers[0].crash(null, 'load');
    expect(cpl.compilerState()).toBe('failed');
    await doc.request('textDocument/hover', {});
    expect(workers).toHaveLength(2);
  });

  it('closes a document on the server and not again', async () => {
    const { LspDoc } = await import('./lsp');
    const doc = new LspDoc(() => 'x');
    await doc.request('textDocument/hover', {});
    doc.close();
    doc.close();
    await settle();
    expect(workers[0].log().filter((m) => m === 'textDocument/didClose')).toHaveLength(1);
  });
});

describe('positions', () => {
  it('ends lines at \\n, \\r\\n and a lone \\r, as the server does', () => {
    const text = 'a\nb\r\nc\rd';
    const starts = lineStarts(text);
    expect(starts).toEqual([0, 2, 5, 7]);
    expect(offset(text, starts, { line: 1, character: 9 })).toBe(3);
    expect(offset(text, starts, { line: 3, character: 0 })).toBe(7);
    expect(offset(text, starts, { line: 9, character: 0 })).toBe(text.length);
  });

  it('never splits a surrogate pair or a \\r\\n in a change', () => {
    expect(change('a𝄞b', 'a𝄠b')).toEqual({ from: 1, to: 3, text: '𝄠' });
    expect(change('a\r\nb', 'a\nb')).toEqual({ from: 1, to: 3, text: '\n' });
    expect(change('abc', 'abc')).toEqual({ from: 3, to: 3, text: '' });
  });
});
