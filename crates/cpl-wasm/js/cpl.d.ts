// The types of cpl.js: the site's language server and runs (plan/next/design/editor/web.md 3,
// lsp.md 9).

export type LspMessage = Record<string, unknown>;

/** The document version a panic was working on, and the request it was answering, if any. */
export interface Failed {
  method: string;
  uri: string;
  version: number | null;
  id: number | string | null;
}

export declare class CplError extends Error {
  kind: 'load' | 'panic' | 'cancelled';
  failed: Failed | null;
}

export declare class Language {
  handle(message: LspMessage): LspMessage[];
  tick(): LspMessage[];
  idle(): boolean;
}

export declare function load(wasm?: URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module): Promise<Language>;

export interface LanguageWorker {
  send(message: LspMessage): void;
  onMessages(f: (messages: LspMessage[]) => void): void;
  onPanic(f: (message: string, failed: Failed | null, kind: 'load' | 'panic') => void): void;
  terminate(): void;
}

export declare function spawnLanguage(): LanguageWorker;

export interface Limits {
  steps?: number;
  outputBytes?: number;
}

export interface LspPosition {
  line: number;
  character: number;
}

export interface LspDiagnostic {
  range: { start: LspPosition; end: LspPosition };
  severity: 1 | 2 | 3 | 4;
  code: string;
  source: string;
  message: string;
  data?: number;
  details?: { headline: string; notes: string[]; help: string | null; helpIsFix: boolean };
}

export interface TraceEvent {
  kind: 'enter' | 'exit' | 'write' | 'bind';
  name: string;
  func: string;
  depth: number;
  frame: number;
  binding?: string;
  values: string[];
  range?: LspDiagnostic['range'];
}

export type CaseSpan = { input: [number, number]; output: [number, number]; complete: boolean };
export type RunResult =
  | { kind: 'diagnostics'; diagnostics: LspDiagnostic[] }
  | {
      kind: 'ran';
      countedCases?: boolean;
      caseSpans?: CaseSpan[];
      /** UTF-8 stdout insertion point, cumulative stderr end, optional zero-based case. */
      debugWrites?: [number, number, number?][];
      recording?: { truncated: boolean; events: TraceEvent[] };
      stdout: string;
      stdoutLossy: boolean;
      truncated: boolean;
      stderr: string;
      steps: number;
      status: 'exit' | 'trap' | 'limit' | 'cancelled';
      exitCode?: number;
      trap?: { code: string; message: string; location?: { uri: string; range: LspDiagnostic['range'] } };
      limit?: 'steps' | 'depth';
    };

export type JobPhase = 'queued' | 'wasm' | 'starting' | 'running' | 'building';
export type JobProgress = (phase: JobPhase) => void;
export type StressRequest = { action: 'plan' } | { action: 'generate'; seed: number; index: number } | { action: 'brute'; name: string };
export type StressTarget = { name: string; of: string; offset: number | null; solution: number | null };
export type StressPlan = {
  kind: 'plan';
  choices: StressTarget[];
  generators: { name: string; offset: number | null }[];
  ranges: { lo: string; hi: string }[];
};
export type StressResult = RunResult | StressPlan | { kind: 'generated'; input: string } | { kind: 'invalid'; message: string };
export type RunRole = 'debug' | 'samples';

export declare function run(source: string, stdin: string, limits: Limits, role: StressRequest): { result: Promise<StressResult>; cancel(): void };
export declare function run(source: string, stdin?: string, limits?: Limits, role?: RunRole, progress?: JobProgress): { result: Promise<RunResult>; cancel(): void };

export declare function warm(): void;
/** Release a replaced preview compiler after queued jobs finish. */
export declare function retire(): void;
/** Runs and builds on a server on the calling thread, reusing the last document across entries. */
export type Runner = {
  run(source: string, stdin: string, limits: Limits, role: StressRequest): Promise<StressResult>;
  run(source: string, stdin?: string, limits?: Limits, role?: RunRole): Promise<RunResult>;
  build(source: string): Promise<BuildResult>;
};

export declare function runner(wasm?: URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module): Promise<Runner>;

/**
 * The `cpl/build` result (lsp.md 9): the C++ a judge takes, its size in bytes, the source limit,
 * where the size stands against it (decision 762: over half warns, over the limit fails) and the
 * judge it is for (the file's `// judge:`, else `generic`).
 */
export type BuildResult =
  | { kind: 'diagnostics'; diagnostics: LspDiagnostic[] }
  | {
      kind: 'built';
      cpp: string;
      bytes: number;
      limit: number;
      fit: 'fits' | 'warn' | 'over';
      judge: { name: string; title: string };
    };

export declare function build(source: string, progress?: JobProgress): { result: Promise<BuildResult>; cancel(): void };

export declare function runHere(source: string, stdin?: string, limits?: Limits, wasm?: URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module): Promise<RunResult>;

export declare function buildHere(source: string, wasm?: URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module): Promise<BuildResult>;
