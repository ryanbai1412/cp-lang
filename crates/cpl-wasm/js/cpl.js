// CP Lang's language server in the browser (plan/next/design/editor/web.md 3): cpl.wasm
// behind the plain functions of crates/cpl-wasm/src/lib.rs, with no server.
//
//   load()           the server on the calling thread: handle(msg), tick(), idle()
//   spawnLanguage()  the server in a Web Worker: send(msg), onMessages(f), onPanic(f)
//   run(source, stdin, limits)  a program run in a worker of its own; cancel() ends it
//
// A panic in the compiler is a trap that kills its instance: `load`'s methods throw a
// CplError of kind "panic", and a worker starts a fresh instance and reports it, so the
// page replays its open documents (web.md 4).

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/**
 * The compiler failed or could not load. `kind` is "load", "panic" or "cancelled"; a panic's
 * `failed` is the `{ method, uri, version }` it was working on, when it was on one document.
 */
export class CplError extends Error {
  constructor(kind, message, failed = null) {
    super(message);
    this.name = "CplError";
    this.kind = kind;
    this.failed = failed;
  }
}

// The document version an LSP message is about, as the server has it.
const about = (message, versions) => {
  const doc = message.params?.textDocument;
  if (typeof doc?.uri !== "string") return null;
  return { method: message.method, uri: doc.uri, version: doc.version ?? versions.get(doc.uri) ?? null, id: message.id ?? null };
};

const WASM = new URL("./cpl.wasm", import.meta.url);
let compiled = null;

async function compile(wasm) {
  if (wasm instanceof WebAssembly.Module) return wasm;
  return fetched(wasm).catch((e) => {
    throw e instanceof CplError ? e : new CplError("load", `cpl: can't compile cpl.wasm: ${e.message}`);
  });
}

async function fetched(wasm) {
  if (wasm instanceof ArrayBuffer || ArrayBuffer.isView(wasm)) return WebAssembly.compile(wasm);
  const url = new URL(wasm, import.meta.url);
  if (url.protocol === "file:") {
    const { readFile } = await import("node:fs/promises");
    return WebAssembly.compile(await readFile(url));
  }
  const response = await fetch(url).catch((e) => {
    throw new CplError("load", `cpl: can't load ${url}: ${e.message}; check the connection and try again`);
  });
  if (!response.ok) throw new CplError("load", `cpl: can't load ${url}: HTTP ${response.status}`);
  return (response.headers.get("content-type") ?? "").startsWith("application/wasm")
    ? WebAssembly.compileStreaming(response)
    : WebAssembly.compile(await response.arrayBuffer());
}

/** cpl.wasm compiled once per page, for every instance and worker; retried after a failure. */
function compiledWasm() {
  return (compiled ??= compile(WASM).catch((e) => ((compiled = null), Promise.reject(e))));
}

/** The language server on the calling thread. `wasm` is cpl.wasm's URL, bytes or module. */
export async function load(wasm = WASM) {
  const module = await (wasm === WASM ? compiledWasm() : compile(wasm));
  return new Language((await WebAssembly.instantiate(module, {})).exports);
}

export class Language {
  #x;
  #dead = null;
  /** Each open document's version, so a panicking request can name the version it was on. */
  #versions = new Map();

  constructor(exports) {
    this.#x = exports;
  }

  /** Takes one LSP message; the messages it answers at once. */
  handle(message) {
    const doc = message.params?.textDocument;
    if (message.method === "textDocument/didOpen" || message.method === "textDocument/didChange") this.#versions.set(doc.uri, doc.version);
    if (message.method === "textDocument/didClose") this.#versions.delete(doc.uri);
    return this.#call(() => {
      const bytes = encoder.encode(JSON.stringify(message));
      // `cpl_input` may grow memory, so the buffer is read after it.
      const at = this.#x.cpl_input(bytes.length);
      new Uint8Array(this.#x.memory.buffer, at, bytes.length).set(bytes);
      this.#x.cpl_handle();
    }, () => about(message, this.#versions));
  }

  /** Runs one unit of queued work; the messages it sends. */
  tick() {
    return this.#call(
      () => this.#x.cpl_tick(),
      () => JSON.parse(this.#read(this.#x.cpl_busy_ptr(), this.#x.cpl_busy_len()) || "null"),
    );
  }

  /** Makes this server serve `cpl/run`; only a run worker's does (web.md 3). */
  allowRuns() {
    this.#x.cpl_allow_runs();
  }

  /** Whether no work is queued. */
  idle() {
    return this.#dead !== null || this.#x.cpl_idle() === 1;
  }

  #call(f, failed) {
    if (this.#dead) throw this.#dead;
    try {
      f();
    } catch (e) {
      const said = this.#read(this.#x.cpl_panic_ptr(), this.#x.cpl_panic_len());
      this.#dead = new CplError("panic", said || `cpl: the compiler stopped: ${e.message}`, failed());
      throw this.#dead;
    }
    return JSON.parse(this.#read(this.#x.cpl_output_ptr(), this.#x.cpl_output_len()));
  }

  #read(ptr, len) {
    return decoder.decode(new Uint8Array(this.#x.memory.buffer, ptr, len));
  }
}

const WORKER = new URL("./cpl.worker.js", import.meta.url);

/**
 * The language server in a worker. `onMessages(f)` gets each batch of messages the server
 * sends; `onPanic(f)` gets a panic's message, the `{ method, uri, version }` it failed on (or
 * null) and its kind ("load" when cpl.wasm did not load), after which the worker holds a fresh server that must be initialized and given every
 * document again, first told to skip that version (`cpl/skip`, web.md 4).
 */
export function spawnLanguage() {
  const worker = new Worker(WORKER, { type: "module" });
  // Compile while the browser loads the worker and its imports. Keep even a
  // fast failure until the worker asks, so only its next request retries.
  const loadModule = () => compiledWasm().then(
    (wasm) => ({ wasm }),
    (e) => ({ wasmError: e.message }),
  );
  let initial = loadModule();
  const listeners = { messages: [], panic: [] };
  worker.onerror = (event) => {
    for (const f of listeners.panic) f(event.message || "Language worker stopped", null, "load");
  };
  worker.onmessage = ({ data }) => {
    if (data.wantWasm) {
      (initial ?? loadModule()).then((reply) => worker.postMessage(reply));
      initial = null;
    }
    if (data.messages) for (const f of listeners.messages) f(data.messages);
    if (data.panic !== undefined) for (const f of listeners.panic) f(data.panic, data.failed ?? null, data.kind ?? "panic");
  };
  return {
    send: (message) => worker.postMessage({ lsp: message }),
    onMessages: (f) => listeners.messages.push(f),
    onPanic: (f) => listeners.panic.push(f),
    terminate: () => worker.terminate(),
  };
}

// The run worker, kept between runs so its server has std checked already (web.md 3): a run
// on a fresh instance checks std again, seconds where a warm one takes milliseconds.
let kept = null;
let queue = Promise.resolve();

function runWorker() {
  if (kept) return kept;
  const r = { worker: new Worker(WORKER, { type: "module" }), settle: null };
  r.worker.onmessage = ({ data }) => r.settle?.(data);
  r.worker.onerror = (e) => {
    if (r.settle) r.settle({ error: e.message, kind: "load" });
    else drop(r); // An idle or warming worker died. Never queue the next run on it.
  };
  return (kept = r);
}

function drop(r) {
  r.worker.terminate();
  if (kept === r) kept = null;
}

/** Release a replaced preview compiler after its last queued job finishes. */
export function retire() {
  queue.then(() => {
    if (kept) drop(kept);
    compiled = null;
  });
}

/** Starts the run worker and has it check std, so the first run is as quick as the next. */
export function warm() {
  compiledWasm().then(
    (wasm) => kept ?? runWorker().worker.postMessage({ warm: true, wasm }),
    () => {},
  );
}

/**
 * Builds and runs `source` on `stdin` on the run worker (web.md 3), one run at a time: the
 * `cpl/run` result (lsp.md 9). The worker instantiates the page's compiled cpl.wasm and keeps
 * its server, so only the first run pays for compiling cpl.wasm and checking std. `cancel()`
 * terminates the worker, starts a fresh one warming, and rejects with kind "cancelled".
 */
export function run(source, stdin = "", limits = {}, role, progress) {
  return onRunWorker({ run: { source, stdin, limits, role } }, progress);
}

/**
 * The `cpl/build` result of `source` (lsp.md 9): the C++ a judge takes and its size, built on the
 * run worker in turn with runs. `cancel()` is a run's.
 */
export function build(source, progress) {
  return onRunWorker({ build: { source } }, progress);
}

// `job` (`{ run }` or `{ build }`) on the run worker, after the jobs before it.
function onRunWorker(job, progress) {
  progress?.("queued");
  let cancel;
  const result = new Promise((resolve, reject) => {
    let state = "queued";
    let r = null;
    let done = () => {};
    cancel = () => {
      if (state === "over") return;
      if (state === "running") {
        drop(r);
        warm();
      }
      done();
      state = "over";
      reject(new CplError("cancelled", "cpl: the run was cancelled"));
    };
    const turn = async () => {
      if (state !== "queued") return;
      let wasm;
      try {
        progress?.("wasm");
        // Release the queue on Stop without cancelling the shared download.
        const stopped = new Promise((resolve) => { done = resolve; });
        wasm = await Promise.race([compiledWasm(), stopped]);
      } catch (e) {
        state = "over";
        return reject(e);
      }
      if (state !== "queued") return;
      state = "running";
      progress?.("starting");
      r = runWorker();
      await new Promise((settled) => {
        done = settled;
        r.settle = (data) => {
          if (data.phase) {
            if (state === "running") progress?.(data.phase);
            return;
          }
          r.settle = null;
          settled();
          if (state !== "running") return;
          state = "over";
          if (data.ran || data.built) return resolve(data.ran ?? data.built);
          drop(r);
          reject(new CplError(data.kind ?? "panic", data.error));
        };
        r.worker.postMessage({ ...job, wasm });
      });
    };
    const enqueue = () => {
      if (state === "queued") queue = queue.then(turn);
    };
    // Background inspection must never own the queue during the download.
    // A foreground retry after Stop needs its own cancellable loading phase.
    if (job.run?.role?.action === "plan") compiledWasm().then(enqueue, reject);
    else enqueue();
  });
  return { result, cancel };
}

/**
 * All entries share a document. Alternating between the generator, solution
 * and brute reuses the compiler snapshot and starts a fresh run each time.
 */
export async function runner(wasm = WASM) {
  const lang = await load(wasm);
  let document;
  let request = 0;
  lang.allowRuns();
  lang.handle({ jsonrpc: "2.0", id: 0, method: "initialize", params: {} });
  lang.handle({ jsonrpc: "2.0", method: "initialized", params: {} });
  const ask = async (method, source, params) => {
    const id = ++request;
    const uri = "untitled:run.cp";
    if (document !== source) {
      const textDocument = { uri, version: id };
      lang.handle(
        document !== undefined
          ? { jsonrpc: "2.0", method: "textDocument/didChange", params: { textDocument, contentChanges: [{ text: source }] } }
          : { jsonrpc: "2.0", method: "textDocument/didOpen", params: { textDocument: { ...textDocument, languageId: "cpl", text: source } } },
      );
      document = source;
    }
    lang.handle({ jsonrpc: "2.0", id, method, params: { textDocument: { uri }, ...params } });
    for (;;) {
      for (const m of lang.tick()) if (m.id === id) return m.result ?? Promise.reject(new CplError("panic", m.error.message));
      if (lang.idle()) throw new CplError("panic", `cpl: the ${method} was never answered`);
    }
  };
  return {
    run: (source, stdin = "", limits = {}, role) => ask("cpl/run", source, {
      stdin, limits, record: role === "debug", caseSpans: role === "samples",
      stress: typeof role === "object" ? role : undefined,
    }),
    build: (source) => ask("cpl/build", source, {}),
  };
}

/** The `cpl/run` of `source` on a server of its own, on the calling thread. */
export async function runHere(source, stdin = "", limits = {}, wasm = WASM) {
  return (await runner(wasm)).run(source, stdin, limits);
}

/** The `cpl/build` of `source` on a server of its own, on the calling thread. */
export async function buildHere(source, wasm = WASM) {
  return (await runner(wasm)).build(source);
}
