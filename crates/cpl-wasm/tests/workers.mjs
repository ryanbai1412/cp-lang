// cpl.js's workers under Node (editor web.md 3), each a real worker thread standing in for a Web
// Worker: the page compiles cpl.wasm once and every worker instantiates that module (audit S8),
// a language worker schedules its ticks without timers (S9), and a worker whose cpl.wasm did not
// load reports it and loads it again on the next message.
// Usage: node workers.mjs CPL_WASM, with cpl.js and cpl.worker.js beside it (scripts/build-wasm.sh).
import { copyFileSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { Worker as Thread } from 'node:worker_threads';
import assert from 'node:assert/strict';

const counted = (scope) => `
  for (const f of ['compile', 'compileStreaming']) {
    const g = WebAssembly[f];
    WebAssembly[f] = (...a) => (${scope}.compiles++, g(...a));
  }`;

// A worker's global scope: `self`, counted compiles, and no timers to schedule on.
const BOOT = `
  const { parentPort, workerData } = require('node:worker_threads');
  const scope = { compiles: 0 };
  ${counted('scope')}
  globalThis.setTimeout = globalThis.setInterval = () => {
    throw new Error('a cpl worker scheduled on a timer');
  };
  const early = [];
  globalThis.self = {
    postMessage: (m) => parentPort.postMessage({ m, compiles: scope.compiles }),
    onmessage: (e) => early.push(e),
  };
  parentPort.on('message', (data) => self.onmessage({ data }));
  import(workerData.url).then(() => early.splice(0).forEach((e) => self.onmessage(e)));
`;

// A worker that throws dies quietly and leaves its page waiting, so the wait has a bound.
setTimeout(() => {
  console.error('workers: timed out waiting on a worker');
  process.exit(1);
}, 60_000).unref();

const page = { compiles: 0, workers: 0, workerCompiles: 0 };
eval(counted('page'));
globalThis.Worker = class {
  constructor(url) {
    page.workers++;
    this.thread = new Thread(BOOT, { eval: true, workerData: { url: String(url) } });
    this.thread.on('message', ({ m, compiles }) => {
      page.workerCompiles = Math.max(page.workerCompiles, compiles);
      this.onmessage?.({ data: m });
    });
    this.thread.on('error', (e) => this.onerror?.(e));
  }
  postMessage(data) {
    this.thread.postMessage(data);
  }
  terminate() {
    this.thread.terminate();
  }
};

const built = dirname(process.argv[2]);
const cpl = await import(pathToFileURL(join(built, 'cpl.js')));

const doubled = 'let n: Int = read()\nprint(n * 2)\n';
for (const stdin of ['21\n', '4\n']) {
  const ran = await cpl.run(doubled, stdin).result;
  assert.equal(ran.stdout, String(2 * parseInt(stdin)) + '\n');
}
assert.deepEqual([page.compiles, page.workers, page.workerCompiles], [1, 1, 0], 'two runs, one compile on the page, one worker kept');

// Each role uses the same document, including after an edit. Only runs
// of the selected entry see its globals and generator stream.
for (const delta of [3, 5]) {
  const source = `${doubled}
@alt(program)
fn brute():
    let n: Int = read()
    print(n + ${delta})

@gen fn input():
    print(gen(1..=8))
`;
  const plan = await cpl.run(source, '', {}, { action: 'plan' }).result;
  assert.equal(plan.choices[0].name, 'brute');
  const draw = { action: 'generate', seed: 1412, index: 0 };
  const input = await cpl.run(source, '', {}, draw).result;
  assert.equal(input.stdout, '5\n');
  const brute = await cpl.run(source, input.stdout, {}, { action: 'brute', name: 'brute' }).result;
  assert.equal(brute.stdout, 5 + delta + '\n');
  assert.equal((await cpl.run(source, input.stdout).result).stdout, '10\n');
  assert.equal((await cpl.run(source, '', {}, draw).result).stdout, input.stdout);
}

// Only opted-in runs get a recording, even on the same document.
const debugSource = 'var total = 0\nfor i in 0..2:\n    total += i + 1\nprint(total)\n';
const recorded = await cpl.run(debugSource, '', {}, 'debug').result;
assert.equal(recorded.stdout, '3\n');
assert.equal(recorded.recording.truncated, false);
const totals = recorded.recording.events.filter(e => e.name === 'total');
assert.deepEqual(totals.map(e => e.values[0]), ['0', '1', '3']);
assert.equal(new Set(totals.map(e => e.binding)).size, 1);
assert.equal(totals.at(-1).range.start.line, 2);
const ordinary = await cpl.run(debugSource).result;
assert.equal(ordinary.recording, undefined);
assert.equal(ordinary.stdout, recorded.stdout);

const cancelled = cpl.run(doubled, '1\n');
cancelled.cancel();
await assert.rejects(cancelled.result, { kind: 'cancelled' });
assert.equal(page.workers, 1, 'a run cancelled before it started starts no worker');

// Runs queue on the kept worker; cancelling the one running ends its worker, and the next run
// is served by a fresh one that warmed meanwhile.
const forever = cpl.run('var i = 0\nwhile true:\n    i += 1\n');
const after = cpl.run(doubled, '5\n');
await new Promise((r) => setTimeout(r, 200));
forever.cancel();
await assert.rejects(forever.result, { kind: 'cancelled' });
assert.equal((await after.result).stdout, '10\n');
assert.equal(page.workers, 2, 'a cancelled run gets a fresh worker');

/** A language worker from `lib`'s cpl.js, with a way to wait for what it sends. */
function language(lib) {
  const lang = lib.spawnLanguage();
  const waiting = [];
  const seen = [];
  const settle = () => {
    for (const w of waiting.splice(0)) {
      const i = seen.findIndex(w.test);
      if (i < 0) waiting.push(w);
      else w.resolve(seen.splice(i, 1)[0]);
    }
  };
  lang.onMessages((ms) => (seen.push(...ms), settle()));
  lang.onPanic((message, failed, kind) => (seen.push({ panic: message, kind }), settle()));
  const next = (test) => new Promise((resolve) => (waiting.push({ test, resolve }), settle()));
  const published = (version) => next((m) => m.params?.version === version).then((m) => m.params.diagnostics);
  return { lang, next, published };
}

const doc = { uri: 'untitled:a', languageId: 'cpl', version: 1, text: 'let x: Int = "a"\nprint(x)\n' };
const open = (lang) => {
  lang.send({ jsonrpc: '2.0', id: 1, method: 'initialize', params: {} });
  lang.send({ jsonrpc: '2.0', method: 'initialized', params: {} });
  lang.send({ jsonrpc: '2.0', method: 'textDocument/didOpen', params: { textDocument: doc } });
};

const editor = language(cpl);
open(editor.lang);
assert.deepEqual((await editor.published(1)).map((d) => d.code), ['E0302']);
const range = { start: { line: 0, character: 13 }, end: { line: 0, character: 16 } };
const change = { textDocument: { uri: doc.uri, version: 2 }, contentChanges: [{ range, text: '1' }] };
editor.lang.send({ jsonrpc: '2.0', method: 'textDocument/didChange', params: change });
assert.deepEqual(await editor.published(2), []);
editor.lang.terminate();
assert.deepEqual([page.compiles, page.workerCompiles], [1, 0], 'the language worker compiles nothing');

// A cpl.wasm that does not compile is a load panic, and the next message loads it again.
const dir = mkdtempSync(join(tmpdir(), 'cpl-workers-'));
try {
  for (const f of ['cpl.js', 'cpl.worker.js']) copyFileSync(join(built, f), join(dir, f));
  writeFileSync(join(dir, 'cpl.wasm'), 'not wasm');
  // Leave the worker idle until compilation fails. It can't ask for the module
  // yet, and the first request must still see that failure, without a retry.
  const before = page.compiles;
  const compile = WebAssembly.compile;
  const first = Promise.withResolvers();
  WebAssembly.compile = (bytes) => {
    WebAssembly.compile = compile;
    const result = compile(bytes);
    first.resolve(result);
    return result;
  };
  const broken = language(await import(pathToFileURL(join(dir, 'cpl.js'))));
  await assert.rejects(first.promise, WebAssembly.CompileError);
  copyFileSync(process.argv[2], join(dir, 'cpl.wasm'));
  open(broken.lang);
  const failed = await broken.next((m) => 'panic' in m);
  assert.equal(failed.kind, 'load', failed.panic);
  assert.equal(page.compiles, before + 1, 'the first load failure reaches the editor');
  open(broken.lang);
  assert.deepEqual((await broken.published(1)).map((d) => d.code), ['E0302']);
  assert.equal(page.compiles, before + 2, 'the next request retries once');
  broken.lang.terminate();

  // An uncaught exception in the worker must reach the editor, even
  // when the worker dies before it can answer its first request.
  writeFileSync(join(dir, 'cpl.worker.js'), 'throw new Error("worker stopped");');
  const crashed = language(await import(pathToFileURL(join(dir, 'cpl.js'))));
  const failure = await crashed.next((m) => 'panic' in m);
  assert.equal(failure.kind, 'load');
  assert.match(failure.panic, /worker stopped/);
  crashed.lang.terminate();

  // A crash while warming has no caller waiting for an error. The next
  // Run must still start a fresh worker after the script is repaired.
  const standby = await import(pathToFileURL(join(dir, 'cpl.js')));
  const original = globalThis.Worker;
  const stopped = Promise.withResolvers();
  globalThis.Worker = class extends original {
    constructor(url) {
      super(url);
      this.thread.once('error', stopped.resolve);
    }
  };
  standby.warm();
  await stopped.promise;
  globalThis.Worker = original;
  copyFileSync(join(built, 'cpl.worker.js'), join(dir, 'cpl.worker.js'));
  assert.equal((await standby.run(doubled, '6\n').result).stdout, '12\n');
  standby.retire();
} finally {
  rmSync(dir, { recursive: true, force: true });
}
const finishing = cpl.run(doubled, '4\n');
cpl.retire();
assert.equal((await finishing.result).stdout, '8\n', 'retiring a compiler lets its queued runs finish');
console.log(`workers: ok (${page.workers} workers, cpl.wasm compiled once per page)`);
// The kept run worker would hold the process open.
process.exit(0);
