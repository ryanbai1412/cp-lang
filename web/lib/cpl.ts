'use client';

import type { BuildResult, LanguageWorker, Limits, LspDiagnostic, RunResult } from '../../crates/cpl-wasm/js/cpl';

export type * from '../../crates/cpl-wasm/js/cpl';

// The shim the site serves at /wasm/cpl.js (crates/cpl-wasm/js/cpl.js; editor web.md 3).
type Shim = {
  spawnLanguage(): LanguageWorker;
  run(source: string, stdin?: string, limits?: Limits): { result: Promise<RunResult>; cancel(): void };
  warm?(): void;
  build(source: string): { result: Promise<BuildResult>; cancel(): void };
};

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
  Object.assign(new Error(`cpl: can't load the compiler: ${message}; check the connection and try again`), { kind: 'load' });

function loadShim(): Promise<Shim> {
  if (state !== 'ready') state = 'loading';
  shim ??= import(/* webpackIgnore: true */ `${location.origin}/wasm/cpl.js`).catch((e: Error) => {
    shim = null;
    state = 'failed';
    throw loadError(e.message);
  });
  return shim;
}

/** A language worker; lsp.ts owns the one the page talks to. The run worker warms beside it. */
export async function spawnLanguage(): Promise<LanguageWorker> {
  const s = await loadShim();
  s.warm?.();
  return s.spawnLanguage();
}

/** How long a run may take in the browser before it is stopped as a timeout (web.md 4). */
export const RUN_MS = 10_000;
let running: { cancel(): void } | null = null;

/**
 * Builds and runs `source` on `stdin` in a run worker of its own (web.md 3): the `cpl/run`
 * result. A run that outlasts `RUN_MS` is stopped and rejects with kind "timeout"; `stop()`
 * rejects it with kind "cancelled".
 */
export async function run(source: string, stdin = '', limits?: Limits): Promise<RunResult> {
  const r = (await loadShim()).run(source, stdin, limits);
  running = r;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      r.cancel();
      reject(Object.assign(new Error(`cpl: the program ran for over ${RUN_MS / 1000} s in the browser and was stopped`), { kind: 'timeout' }));
    }, RUN_MS);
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
 * The C++ a judge takes for `source` (lsp.md 9 `cpl/build`), built on the run worker.
 * `stop()` cancels it like a run.
 */
export async function build(source: string): Promise<BuildResult> {
  const r = (await loadShim()).build(source);
  running = r;
  try {
    const result = await r.result;
    state = 'ready';
    return result;
  } catch (e) {
    if ((e as { kind?: string }).kind === 'load') {
      state = 'failed';
      throw loadError((e as Error).message);
    }
    throw e;
  } finally {
    if (running === r) running = null;
  }
}

/** The source limit every judge takes (decision 762): a build over it fails, one over `SOURCE_WARN` warns. */
export const SOURCE_LIMIT = 32 * 1024;
export const SOURCE_WARN = SOURCE_LIMIT / 2;

/** Where C++ of `bytes` stands against the source limit. */
export function fit(bytes: number): 'fits' | 'warn' | 'over' {
  return bytes > SOURCE_LIMIT ? 'over' : bytes > SOURCE_WARN ? 'warn' : 'fits';
}

/** Cancels the run in progress, if any, terminating its worker. */
export function stop() {
  running?.cancel();
}

export type Severity = 'error' | 'warning' | 'note' | 'hint';
export const severity = (d: LspDiagnostic): Severity => (['error', 'warning', 'note', 'hint'] as const)[d.severity - 1] ?? 'error';

/** A run as the site's output panes show it. */
export interface Ran {
  stdout: string;
  stderr: string;
  ok: boolean;
  diagnostics: LspDiagnostic[];
}

/** What a `cpl/run` result shows: its output, and the error that ended it on stderr. */
export function ran(r: RunResult): Ran {
  if (r.kind === 'diagnostics') return { stdout: '', stderr: '', ok: false, diagnostics: r.diagnostics };
  const notes: string[] = [];
  if (r.truncated) notes.push('cpl: the output was cut at the output limit');
  if (r.stdoutLossy) notes.push('cpl: the output was not UTF-8; bytes that were not are shown as U+FFFD');
  if (r.status === 'trap' && r.trap) {
    const at = r.trap.location ? ` at line ${r.trap.location.range.start.line + 1}` : '';
    notes.push(`error[${r.trap.code}]: ${r.trap.message}${at}`);
  }
  if (r.status === 'limit') notes.push(r.limit === 'depth' ? 'cpl: the program recursed too deep' : `cpl: the program was stopped after ${r.steps} steps (the step limit)`);
  if (r.status === 'exit' && r.exitCode) notes.push(`cpl: the program exited with code ${r.exitCode}`);
  const stderr = [r.stderr.replace(/\n$/, ''), ...notes].filter(Boolean).join('\n');
  return { stdout: r.stdout, stderr, ok: r.status === 'exit' && !r.exitCode, diagnostics: [] };
}

export const cpl = { run: async (source: string, stdin = '') => ran(await run(source, stdin)) };
