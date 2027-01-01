// Long-lived `cpl lsp` servers answering `cpl/run` (plan/next/design/editor/lsp.md 9). A
// server checks std once, where each `cpl run` process checks it again (about a second), so
// the thousands of programs gen-ref runs fit its prebuild budget.
import { spawn } from 'node:child_process';
import { availableParallelism } from 'node:os';
import { cplBin } from './cpl-bin.mjs';

function server(bin) {
  const p = spawn(bin, ['lsp'], { stdio: ['pipe', 'pipe', 'inherit'] });
  const waiters = new Map();
  let buf = Buffer.alloc(0);
  let id = 0;
  p.stdout.on('data', (d) => {
    buf = Buffer.concat([buf, d]);
    for (;;) {
      const head = buf.indexOf('\r\n\r\n');
      if (head < 0) return;
      const n = Number(/Content-Length: (\d+)/i.exec(buf.subarray(0, head).toString())[1]);
      if (buf.length < head + 4 + n) return;
      const m = JSON.parse(buf.subarray(head + 4, head + 4 + n).toString());
      buf = buf.subarray(head + 4 + n);
      if (m.id != null && waiters.has(m.id)) (waiters.get(m.id)(m), waiters.delete(m.id));
    }
  });
  const gone = new Promise((done) => p.on('close', () => done({ error: { message: 'cpl lsp exited' } })));
  const send = (m) => p.stdin.write((s => `Content-Length: ${Buffer.byteLength(s)}\r\n\r\n${s}`)(JSON.stringify({ jsonrpc: '2.0', ...m })));
  const request = (method, params) => {
    const n = ++id;
    send({ id: n, method, params });
    return Promise.race([new Promise((r) => waiters.set(n, r)), gone]);
  };
  const ready = request('initialize', { capabilities: {} }).then(() => send({ method: 'initialized', params: {} }));
  p.stdin.on('error', () => {});
  // Each server handles one example at a time. Replace the entire document
  // so the compiler can reuse answers without retaining a file per example.
  const uri = 'file:///cpl-lsp/example.cp';
  let version = 0;
  const run = (source, stdin, limits) => {
    const textDocument = { uri, version: ++version };
    if (version === 1) {
      send({ method: 'textDocument/didOpen', params: { textDocument: { ...textDocument, languageId: 'cpl', text: source } } });
    } else {
      send({ method: 'textDocument/didChange', params: { textDocument, contentChanges: [{ text: source }] } });
    }
    return request('cpl/run', { textDocument: { uri }, stdin, limits });
  };
  return { p, run, ready };
}

/**
 * `jobs` servers sharing one queue. `run(source, stdin, ms, limits)` is the `cpl/run` result, or
 * `{ kind: "timeout" }` when it takes over `ms` (the server is then replaced).
 */
export function lspPool(jobs = Math.min(16, availableParallelism()), bin = cplBin()) {
  const idle = Array.from({ length: jobs }, () => server(bin));
  const queue = [];
  const take = () => (idle.length ? Promise.resolve(idle.pop()) : new Promise((r) => queue.push(r)));
  const give = (s) => (queue.length ? queue.shift()(s) : idle.push(s));
  return {
    async run(source, stdin = '', ms = 10_000, limits = {}) {
      let s = await take();
      await s.ready;
      let timer;
      const late = new Promise((r) => (timer = setTimeout(() => r(null), ms)));
      const answer = await Promise.race([s.run(source, stdin, limits), late]);
      clearTimeout(timer);
      if (!answer?.result) {
        s.p.kill();
        s = server(bin);
      }
      give(s);
      if (!answer) return { kind: 'timeout' };
      return answer.result ?? { kind: 'error', message: answer.error.message };
    },
    close() {
      for (const s of idle) s.p.kill();
    },
  };
}
