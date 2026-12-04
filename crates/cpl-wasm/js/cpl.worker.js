// The worker behind cpl.js's `spawnLanguage` and `run` (web.md 3). Neither compiles cpl.wasm:
// the page compiles it once and sends the module, so a run starts at instantiation.
//
// A language worker takes `{ lsp }` messages: each is handed to the server as it arrives, and
// queued work runs one tick per task while none waits, so a new edit cancels or supersedes work
// between ticks. Ticks are scheduled through a MessageChannel, which no browser clamps the way it
// clamps nested timeouts. The worker asks the page for the module with `{ wantWasm }` and is
// answered `{ wasm }` or `{ wasmError }`. It posts `{ messages }` per batch, and
// `{ panic, kind, failed }` when the compiler trapped or did not load, then serves on a fresh
// instance. A run worker takes one `{ run, wasm }` and posts `{ ran }` or `{ error, kind }`.

import { CplError, load, runHere } from "./cpl.js";

const inbox = [];
let lang = null;
let pumping = false;
let module = null;
let asked = null;

const post = (messages) => messages.length && self.postMessage({ messages });

const ticks = new MessageChannel();
ticks.port1.onmessage = () => pump();

/** The page's compiled cpl.wasm: asked for once, and again only after it failed to load. */
function wasm() {
  if (module) return module;
  if (!asked) {
    let answer;
    const promise = new Promise((resolve, reject) => (answer = { resolve, reject }));
    asked = { promise, ...answer };
    self.postMessage({ wantWasm: true });
  }
  return asked.promise;
}

function answered({ wasm: got, wasmError }) {
  const waiting = asked;
  asked = null;
  if (got) waiting?.resolve((module = got));
  else waiting?.reject(new CplError("load", wasmError));
}

// One pump at a time: messages that come while it waits on the module or `load` stay in the
// inbox for it, so one instance serves them all, in order.
async function pump() {
  try {
    lang ??= await load(await wasm());
    while (inbox.length) post(lang.handle(inbox.shift()));
    if (!lang.idle()) post(lang.tick());
  } catch (e) {
    pumping = false;
    lang = null;
    inbox.length = 0;
    // The request the compiler trapped on still gets an answer, so the editor never waits on it.
    const id = e.failed?.id;
    if (id !== undefined && id !== null) post([{ jsonrpc: "2.0", id, error: { code: -32603, message: "the compiler hit a bug on this request" } }]);
    self.postMessage({ panic: e.message, kind: e.kind ?? "panic", failed: e.failed ?? null });
    return;
  }
  pumping = false;
  if (inbox.length || !lang.idle()) schedule();
}

function schedule() {
  if (pumping) return;
  pumping = true;
  ticks.port2.postMessage(null);
}

self.onmessage = async ({ data }) => {
  if (data.run) {
    const { source, stdin, limits } = data.run;
    try {
      self.postMessage({ ran: await runHere(source, stdin, limits, data.wasm) });
    } catch (e) {
      self.postMessage({ error: e.message, kind: e.kind ?? "panic" });
    }
    return;
  }
  if ("wasm" in data || "wasmError" in data) return answered(data);
  inbox.push(data.lsp);
  schedule();
};
