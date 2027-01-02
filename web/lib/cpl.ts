'use client';

import type { BuildResult, JobProgress, LanguageWorker, Limits, LspDiagnostic, RunResult, RunRole, StressRequest, StressResult } from '../../crates/cpl-wasm/js/cpl';

export type * from '../../crates/cpl-wasm/js/cpl';

// The shim the site serves at /wasm/cpl.js (crates/cpl-wasm/js/cpl.js; editor web.md 3).
type Shim = Pick<typeof import('../../crates/cpl-wasm/js/cpl'), 'spawnLanguage' | 'run' | 'warm' | 'retire' | 'build'>;

type State = 'idle' | 'loading' | 'ready' | 'failed';
let shim: Promise<Shim> | null = null;
let state: State = 'idle';

/** Whether the compiler has been asked for yet; loading it fetches cpl.wasm. */
export const started = () => state !== 'idle';
/** Whether the compiler has answered, is still loading, or couldn't load. */
export const compilerState = () => state;
/** What the language client saw: the server answered, or the compiler did not load. */
export const compilerIs = (s: 'ready' | 'failed') => {
  state = s;
};

const loadError = (message: string) =>
  Object.assign(new Error(`cpl: can't load the compiler: ${message.replace(/^cpl: /, '').replace(/; check the connection and try again$/, '')}; check the connection and try again`), { kind: 'load' });

export let compilerVersion = process.env.NEXT_PUBLIC_CPL_VERSION ?? '';
let generation = '';
// The editor can request diagnostics before the first build has finished.
const firstBuild = process.env.NEXT_PUBLIC_PLAY_PREVIEW && typeof window !== 'undefined' && /^\/play\/?$/.test(location.pathname)
  ? Promise.withResolvers<Shim>() : null;

export async function activateCompiler(build: string, version: string) {
  if (build === generation) {
    compilerVersion = version;
    return false;
  }
  const next: Shim = await import(/* webpackIgnore: true */ `${location.origin}/wasm/${build}/cpl.js`);
  const replacing = !!generation;
  if (replacing) void shim?.then((previous) => previous.retire?.());
  generation = build;
  compilerVersion = version;
  shim = Promise.resolve(next);
  firstBuild?.resolve(next);
  return replacing;
}

function loadShim(): Promise<Shim> {
  if (state !== 'ready') state = 'loading';
  if (!shim && firstBuild) return firstBuild.promise;
  shim ??= import(/* webpackIgnore: true */ `${location.origin}/wasm/cpl.js`).catch((e: Error) => {
    shim = null;
    state = 'failed';
    throw loadError(e.message);
  });
  return shim;
}

/** A language worker; lsp.ts owns the one the page talks to. */
export async function spawnLanguage(): Promise<LanguageWorker> {
  const s = await loadShim();
  return s.spawnLanguage();
}

/** Speculative only: Run itself never waits for diagnostics. */
export function warmRunner() {
  void shim?.then((s) => s.warm?.());
}

/** How long a run may take in the browser before it is stopped as a timeout (web.md 4).
 * This includes WASM startup, which shares CPU with Cargo in local previews. */
export const RUN_MS = process.env.NEXT_PUBLIC_PLAY_PREVIEW ? 60_000 : 10_000;
let running: { cancel(): void } | null = null;

/**
 * Builds and runs `source` on `stdin` in a run worker of its own (web.md 3): the `cpl/run`
 * result. A run that outlasts `RUN_MS` is stopped and rejects with kind "timeout"; `stop()`
 * rejects it with kind "cancelled".
 */
export async function run(source: string, stdin = '', limits?: Limits, signal?: AbortSignal, role?: RunRole, progress?: JobProgress): Promise<RunResult> {
  const worker = await loadShim();
  signal?.throwIfAborted();
  return withSignal(worker.run(source, stdin, limits, role, progress), signal);
}

export async function stressStep(source: string, request: StressRequest, signal: AbortSignal, input = ''): Promise<StressResult> {
  const worker = await loadShim();
  signal.throwIfAborted();
  return withSignal(worker.run(source, input, { outputBytes: 65536 }, request), signal);
}

async function withSignal<T>(job: { result: Promise<T>; cancel(): void }, signal?: AbortSignal) {
  const cancel = () => job.cancel();
  signal?.addEventListener('abort', cancel);
  try {
    return await settle(job, RUN_MS);
  } finally {
    signal?.removeEventListener('abort', cancel);
  }
}

/** `r`'s result, cancelled after `ms` if given; `r` is the job `stop()` cancels until then. */
async function settle<T>(r: { result: Promise<T>; cancel(): void }, ms?: number): Promise<T> {
  running = r;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_, reject) => {
    if (ms === undefined) return;
    timer = setTimeout(() => {
      // The worker rejects synchronously on cancel. Settle the timeout first.
      reject(Object.assign(new Error(`cpl: the program ran for over ${ms / 1000} s in the browser and was stopped`), { kind: 'timeout' }));
      r.cancel();
    }, ms);
  });
  try {
    const result = await Promise.race([r.result, timeout]);
    state = 'ready';
    return result;
  } catch (e) {
    if ((e as { kind?: string }).kind === 'load') {
      state = 'failed';
      throw loadError((e as Error).message);
    }
    throw e;
  } finally {
    clearTimeout(timer);
    if (running === r) running = null;
  }
}

/**
 * The C++ a judge takes for `source` (lsp.md 9 `cpl/build`), built on the run worker, with its
 * size against the source limit. `stop()` cancels it like a run.
 */
export async function build(source: string, progress?: JobProgress): Promise<BuildResult> {
  return settle((await loadShim()).build(source, progress));
}

/** Cancels the run in progress, if any, terminating its worker. */
export function stop() {
  running?.cancel();
}

export type Severity = 'error' | 'warning' | 'note' | 'hint';
export const severity = (d: LspDiagnostic): Severity => (['error', 'warning', 'note', 'hint'] as const)[d.severity - 1] ?? 'error';

/** A run as the site's output panes show it. */
export interface Ran {
  transcript?: { text: string; logs: { start: number; end: number; test?: number }[]; remainder: string };
  stdout: string;
  stderr: string;
  ok: boolean;
  diagnostics: LspDiagnostic[];
}

// Keep the judge streams intact. Translate disjoint byte slices once, before rendering.
function transcript(r: Extract<RunResult, { kind: 'ran' }>, stderr: string): Ran['transcript'] {
  if (!r.debugWrites?.length || r.stdoutLossy || r.truncated) return;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
  const out = encoder.encode(r.stdout), err = encoder.encode(r.stderr);
  const logs = [];
  let output = 0, debug = 0, text = '', consumed = 0;
  try {
    for (const [at, end, test] of r.debugWrites) {
      if (!Number.isInteger(at) || !Number.isInteger(end) || at < output || at > out.length || end < debug || end > err.length) return;
      text += decoder.decode(out.subarray(output, at));
      const start = text.length;
      const message = decoder.decode(err.subarray(debug, end));
      text += message;
      consumed += message.length;
      logs.push({ start, end: text.length, test });
      output = at;
      debug = end;
    }
    text += decoder.decode(out.subarray(output));
  } catch {
    return;
  }
  return { text, logs, remainder: stderr.slice(consumed) };
}

/** What a `cpl/run` result shows: its output, and the error that ended it on stderr. */
export function ran(r: RunResult): Ran {
  if (r.kind === 'diagnostics') return { stdout: '', stderr: '', ok: false, diagnostics: r.diagnostics };
  const notes: string[] = [];
  if (r.truncated) notes.push('cpl: the output was cut at the output limit');
  if (r.stdoutLossy) notes.push('cpl: the output was not UTF-8; bytes that were not are shown as U+FFFD');
  // The runner includes the trap with its stack and locals on stderr.
  // Fall back to the structured diagnostic when only that was supplied.
  if (r.status === 'trap' && r.trap && !r.stderr.includes(`trap: ${r.trap.code}:`)) {
    const at = r.trap.location ? ` at line ${r.trap.location.range.start.line + 1}` : '';
    notes.push(`error[${r.trap.code}]: ${r.trap.message}${at}`);
  }
  if (r.status === 'limit') notes.push(r.limit === 'depth' ? 'cpl: the program recursed too deep' : `cpl: the program was stopped after ${r.steps} steps (the step limit)`);
  if (r.status === 'exit' && r.exitCode) notes.push(`cpl: the program exited with code ${r.exitCode}`);
  const stderr = [r.stderr.replace(/\n$/, ''), ...notes].filter(Boolean).join('\n');
  return { stdout: r.stdout, stderr, transcript: transcript(r, stderr), ok: r.status === 'exit' && !r.exitCode && !r.truncated && !r.stdoutLossy, diagnostics: [] };
}

export function formatDiagnostics(diagnostics: LspDiagnostic[]): string {
  return diagnostics
    .map((d) => `${severity(d)}[${d.code}]: ${d.message.replace(/\n/g, '\n  ')}\n  --> line ${d.range.start.line + 1}`)
    .join('\n\n');
}
