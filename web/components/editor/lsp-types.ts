import type { EditorView } from "@codemirror/view";
import type { LspDiagnostic, LspPosition } from "@/lib/cpl";

export type Position = LspPosition;
export type Range = LspDiagnostic["range"];
export type Location = { uri: string; range: Range };
export type TextEdit = { range: Range; newText: string };

export type AskAt = <T>(view: EditorView, method: string, pos: number, extra?: object) => Promise<T | null>;

export type Lsp = {
  editable: boolean;
  uri: (view: EditorView) => string;
  request: <T>(view: EditorView, method: string, params?: object) => Promise<T | null>;
  toLsp: (view: EditorView, pos: number) => Position;
  fromLsp: (view: EditorView, p: Position) => number | null;
  wanted: (view: EditorView) => boolean;
  go: (view: EditorView, loc: Location) => void | Promise<void>;
};
