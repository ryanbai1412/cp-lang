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
}

export type RunResult =
  | { kind: 'diagnostics'; diagnostics: LspDiagnostic[] }
  | {
      kind: 'ran';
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

export declare function run(source: string, stdin?: string, limits?: Limits): { result: Promise<RunResult>; cancel(): void };

export declare function warm(): void;
export declare function runner(wasm?: URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module): Promise<(source: string, stdin?: string, limits?: Limits) => Promise<RunResult>>;
export declare function runHere(source: string, stdin?: string, limits?: Limits, wasm?: URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module): Promise<RunResult>;
