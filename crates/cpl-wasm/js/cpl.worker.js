// The worker behind cpl.js's `spawnLanguage` and `run` (web.md 3). A language worker takes
// `{ lsp }` messages: each is handed to the server as it arrives, and queued work runs one tick
// per task while none waits, so a new edit cancels or supersedes work between ticks. It posts
// `{ messages }` per batch, and `{ panic }` when the compiler trapped, then serves on a fresh
// instance. A run worker takes one `{ run }` and posts `{ ran }` or `{ error, kind }`.

import { CplError, load, runHere } from "./cpl.js";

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
    if (e instanceof CplError && e.kind === "load") self.postMessage({ panic: e.message, kind: "load" });
    else self.postMessage({ panic: e.message });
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
