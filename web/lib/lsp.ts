'use client';

import { compilerIs, spawnLanguage, warmRunner, type Failed, type LanguageWorker, type LspDiagnostic } from './cpl';

// The page's client of the language server in the language worker (editor web.md 3-5): every
// editor is one document on it. Messages go out in order over the worker's queue; replies and
// pushed diagnostics come back as the server sends them. After a panic the worker holds a fresh
// server, which is initialized, told to skip the version that panicked, and given every open
// document again.

type Message = { id?: number; method?: string; params?: Record<string, unknown>; result?: unknown; error?: { code: number; message: string } };

/** What the server's `initialize` reply advertises. */
export type Capabilities = Record<string, unknown>;

export type QuickFix = {
  title: string;
  preview?: { code: string; when?: string };
  apply: () => void;
};

/** A diagnostic placed in its document's current text, by UTF-16 offset. */
export interface Placed {
  from: number;
  to: number;
  diagnostic: LspDiagnostic;
  /** Its quick fixes, each applied by a button on the diagnostic. */
  fixes?: Promise<QuickFix[]>;
}

// One change sent for a document: `[from, to)` of the text before it became `length` long.
type Edit = { version: number; from: number; to: number; length: number };

class Open {
  version = 0;
  /** The text the current server has; null when it has none. */
  sent: string | null = null;
  /** The texts of versions a diagnostics push may still be about, and the edits since each. */
  texts = new Map<number, string>();
  edits: Edit[] = [];

  constructor(
    readonly text: () => string,
    readonly show?: (placed: Placed[]) => void,
  ) {}
}

const docs = new Map<string, Open>();
let server: Promise<LanguageWorker> | null = null;
let advertised: Promise<Capabilities> = Promise.resolve({});
let ids = 1;
let names = 0;
const waiting = new Map<number, (m: Message) => void>();
const panics: number[] = [];
let broken: string | null = null;
const brokenListeners = new Set<(message: string) => void>();

const send = (w: LanguageWorker, method: string, params: object) => w.send({ jsonrpc: '2.0', method, params });

function ask(w: LanguageWorker, method: string, params: object): Promise<Message> {
  const id = ids++;
  return new Promise((resolve) => {
    waiting.set(id, resolve);
    w.send({ jsonrpc: '2.0', id, method, params });
  });
}

function connect(): Promise<LanguageWorker> {
  if (broken) return Promise.reject(Object.assign(new Error(broken), { kind: 'panic' }));
  server ??= spawnLanguage().then(
    (w) => {
      w.onMessages((ms) => ms.forEach(receive));
      w.onPanic((message, failed, kind) => panicked(w, message, failed, kind));
      initialize(w, null);
      return w;
    },
    (e) => {
      server = null;
      compilerIs('failed');
      throw e;
    },
  );
  return server;
}

// Retain the editor and its open documents. Re-open the current text, even
// if it changed while the replacement module was downloading.
export async function reconnect() {
  const previous = await server?.catch(() => null);
  previous?.terminate();
  for (const resolve of waiting.values()) resolve({ error: { code: -32800, message: 'Compiler replaced' } });
  waiting.clear();
  server = null;
  panics.length = 0;
  broken = null;
  warmed = false;
  if (docs.size) syncAll(await connect());
}

function initialize(w: LanguageWorker, skip: Failed | null) {
  for (const d of docs.values()) {
    d.sent = null;
    d.texts.clear();
    d.edits = [];
  }
  const init = ask(w, 'initialize', { capabilities: { general: { positionEncodings: ['utf-16'] } } });
  advertised = init.then((m) => {
    if (m.error) throw Object.assign(new Error(m.error.message), { kind: 'panic' });
    compilerIs('ready');
    return (m.result as { capabilities?: Capabilities }).capabilities ?? {};
  });
  advertised.catch(() => {});
  send(w, 'initialized', {});
  if (skip && skip.version !== null) send(w, 'cpl/skip', { textDocument: { uri: skip.uri, version: skip.version } });
}

function panicked(w: LanguageWorker, message: string, failed: Failed | null, kind: 'load' | 'panic') {
  // A request in flight is not asked again at the same version (web.md 4).
  for (const resolve of waiting.values()) resolve({ error: { code: -32603, message } });
  waiting.clear();
  if (kind === 'load') {
    w.terminate();
    server = null;
    compilerIs('failed');
    if (process.env.NEXT_PUBLIC_PLAY_PREVIEW) for (const f of brokenListeners) f(message);
    return;
  }
  const now = Date.now();
  panics.push(now);
  while (panics[0] < now - 60_000) panics.shift();
  if (panics.length >= 3) {
    broken = message;
    w.terminate();
    server = null;
    for (const f of brokenListeners) f(message);
    return;
  }
  initialize(w, failed);
  syncAll(w);
}

let warmed = false;

function receive(m: Message) {
  if (m.id !== undefined && m.method === undefined) {
    waiting.get(m.id)?.(m);
    waiting.delete(m.id);
  } else if (m.method === 'textDocument/publishDiagnostics') {
    const p = m.params as { uri: string; version?: number; diagnostics: LspDiagnostic[] };
    const d = docs.get(p.uri);
    if (d?.show) place(d, p.version, p.diagnostics);
    // Don't have two workers check std while the first edit is waiting for diagnostics.
    if (!warmed && d && (p.version === undefined || p.version === d.version)) {
      warmed = true;
      warmRunner();
    }
  }
}

// Shows a push about `version` in the current text: placed in that version's text, then moved
// through the edits since. A push is about a version the server had when it sent it, which edits
// sent meanwhile may have passed.
function place(d: Open, version: number | undefined, list: LspDiagnostic[]) {
  if (version === undefined) return d.show!([]);
  const text = d.texts.get(version);
  if (text === undefined) return;
  const later = d.edits.filter((e) => e.version > version);
  const starts = lineStarts(text);
  d.show!(
    list.flatMap((diagnostic) => {
      let from = offset(text, starts, diagnostic.range.start);
      let to = offset(text, starts, diagnostic.range.end);
      for (const e of later) {
        if (e.to <= from) {
          const shift = e.length - (e.to - e.from);
          from += shift;
          to += shift;
        } else if (e.from < to) {
          // The text the error described no longer exists. Never underline
          // the replacement with the previous program's error.
          return [];
        }
      }
      // The action index is local to a particular diagnostics publication.
      return [{ from, to: Math.max(from, to), diagnostic: later.length ? { ...diagnostic, data: undefined } : diagnostic }];
    }),
  );
  for (const v of d.texts.keys()) if (v < version) d.texts.delete(v);
  d.edits = later;
}

/** Where each line of `text` starts, a line ending at `\n`, `\r\n` or `\r` as the server has it. */
export function lineStarts(text: string): number[] {
  const starts = [0];
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === '\n' || (c === '\r' && text[i + 1] !== '\n')) starts.push(i + 1);
  }
  return starts;
}

/** The offset of an LSP position (UTF-16) in `text`, clamped to its line. */
export function offset(text: string, starts: number[], p: { line: number; character: number }): number {
  if (p.line >= starts.length) return text.length;
  const start = starts[p.line];
  let end = p.line + 1 < starts.length ? starts[p.line + 1] : text.length;
  while (end > start && (text[end - 1] === '\n' || text[end - 1] === '\r')) end--;
  return Math.min(start + p.character, end);
}

function position(starts: number[], at: number) {
  let lo = 0;
  let hi = starts.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (starts[mid] <= at) lo = mid;
    else hi = mid - 1;
  }
  return { line: lo, character: at - starts[lo] };
}

/**
 * The one change that turns `was` into `now`: `[from, to)` of `was` and what replaces it. It
 * never splits a surrogate pair or a `\r\n`, which no LSP position can point inside.
 */
export function change(was: string, now: string): { from: number; to: number; text: string } {
  const most = Math.min(was.length, now.length);
  let from = 0;
  while (from < most && was[from] === now[from]) from++;
  let tail = 0;
  while (tail < most - from && was[was.length - 1 - tail] === now[now.length - 1 - tail]) tail++;
  const inside = (s: string, at: number) => /[\uDC00-\uDFFF]/.test(s[at] ?? '') || (s[at - 1] === '\r' && s[at] === '\n');
  while (from > 0 && (inside(was, from) || inside(now, from))) from--;
  while (tail > 0 && (inside(was, was.length - tail) || inside(now, now.length - tail))) tail--;
  return { from, to: was.length - tail, text: now.slice(from, now.length - tail) };
}

function sync(w: LanguageWorker, uri: string, d: Open) {
  const text = d.text();
  if (d.sent === text) return;
  d.version += 1;
  if (d.sent === null) {
    send(w, 'textDocument/didOpen', { textDocument: { uri, languageId: 'cpl', version: d.version, text } });
  } else {
    const c = change(d.sent, text);
    const starts = lineStarts(d.sent);
    const range = { start: position(starts, c.from), end: position(starts, c.to) };
    send(w, 'textDocument/didChange', { textDocument: { uri, version: d.version }, contentChanges: [{ range, text: c.text }] });
    d.edits.push({ version: d.version, from: c.from, to: c.to, length: c.text.length });
  }
  d.sent = text;
  d.texts.set(d.version, text);
}

function syncAll(w: LanguageWorker) {
  for (const [uri, d] of docs) sync(w, uri, d);
}

const result = <T>(m: Message) => (m.result ?? null) as T | null;

/** The server's capabilities, once it is running. */
export const capabilities = async (): Promise<Capabilities> => {
  await connect();
  return advertised;
};

/** Calls `f` with the message of the panic that made the page stop restarting the compiler. */
export function onBroken(f: (message: string) => void): () => void {
  brokenListeners.add(f);
  if (broken) f(broken);
  return () => brokenListeners.delete(f);
}

export class LspDoc {
  readonly uri = `file:///editor-${++names}.cp`;

  /** `show` gets the document's diagnostics each time the server pushes them. */
  constructor(text: () => string, show?: (placed: Placed[]) => void) {
    docs.set(this.uri, new Open(text, show));
  }

  /** Sends the document's current text, starting the compiler unless `start` is false. */
  sync(start = true) {
    if (!server && !start) return;
    connect()
      .then((w) => docs.has(this.uri) && syncAll(w))
      .catch(() => {});
  }

  /** Sends the editor's current text if the server doesn't have it, then the request; its result or null. */
  async request<T>(method: string, params: object): Promise<T | null> {
    const w = await connect();
    syncAll(w);
    return result<T>(await ask(w, method, { textDocument: { uri: this.uri }, ...params }));
  }

  /** A request about no document, such as `completionItem/resolve`. */
  static async request<T>(method: string, params: object): Promise<T | null> {
    const w = await connect();
    syncAll(w);
    return result<T>(await ask(w, method, params));
  }

  close() {
    const d = docs.get(this.uri);
    docs.delete(this.uri);
    if (d?.sent != null && server)
      server.then((w) => d.sent !== null && send(w, 'textDocument/didClose', { textDocument: { uri: this.uri } })).catch(() => {});
  }
}
