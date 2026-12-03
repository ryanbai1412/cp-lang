// The worker behind cpl.js's `spawnLanguage` and `run` (web.md 3). A language worker takes
// `{ lsp }` messages: each is handed to the server as it arrives, and queued work runs one tick
// per task while none waits, so a new edit cancels or supersedes work between ticks. It posts
// `{ messages }` per batch, and `{ panic, kind, failed }` when the compiler trapped or did not
// load, then serves on a fresh instance. A run worker takes one `{ run }` and posts `{ ran }` or `{ error, kind }`.

import { load, runHere } from "./cpl.js";

const inbox = [];
let lang = null;
let pumping = false;

const post = (messages) => messages.length && self.postMessage({ messages });

async function pump() {
  pumping = false;
  try {
    lang ??= await load();
    while (inbox.length) post(lang.handle(inbox.shift()));
    if (!lang.idle()) post(lang.tick());
  } catch (e) {
    lang = null;
    inbox.length = 0;
    // The request the compiler trapped on still gets an answer, so the editor never waits on it.
    const id = e.failed?.id;
    if (id !== undefined && id !== null) post([{ jsonrpc: "2.0", id, error: { code: -32603, message: "the compiler hit a bug on this request" } }]);
    self.postMessage({ panic: e.message, kind: e.kind ?? "panic", failed: e.failed ?? null });
    return;
  }
  if (inbox.length || !lang.idle()) schedule();
}

function schedule() {
  if (pumping) return;
  pumping = true;
  setTimeout(pump, 0);
}

self.onmessage = async ({ data }) => {
  if (data.run) {
    const { source, stdin, limits } = data.run;
    try {
      self.postMessage({ ran: await runHere(source, stdin, limits) });
    } catch (e) {
      self.postMessage({ error: e.message, kind: e.kind ?? "panic" });
    }
    return;
  }
  inbox.push(data.lsp);
  schedule();
};
