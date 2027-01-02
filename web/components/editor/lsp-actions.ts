// The language server's editing and navigation requests, beyond the hover,
// completion, signature help and definition in intelligence.ts: occurrences,
// references, rename, quick fixes, formatting, folding, outlines and semantic
// tokens (plan/next/design/editor/lsp.md 7). Every one
// asks the server; none of it is worked out here.
import { isolateHistory } from "@codemirror/commands";
import { foldGutter, foldKeymap, foldService } from "@codemirror/language";
import {
  EditorSelection,
  EditorState,
  Facet,
  type Extension,
  type Range as CmRange,
  StateEffect,
  StateField,
  type TransactionSpec,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  keymap,
  showTooltip,
  type Tooltip,
  type ViewUpdate,
  ViewPlugin,
  WidgetType,
} from "@codemirror/view";
import { capabilities, type Placed, type QuickFix } from "@/lib/lsp";

type Position = { line: number; character: number };
type Range = { start: Position; end: Position };
type Location = { uri: string; range: Range };
type TextEdit = { range: Range; newText: string };
type WorkspaceEdit = {
  changes?: Record<string, TextEdit[]>;
  documentChanges?: { textDocument?: { uri: string }; edits?: TextEdit[] }[];
};
type Symbol = {
  name: string;
  detail?: string;
  range?: Range;
  selectionRange?: Range;
  location?: Location;
  children?: Symbol[];
};



export type Lsp = {
  editable: boolean;
  uri: (view: EditorView) => string;
  request: <T>(view: EditorView, method: string, params?: object) => Promise<T | null>;
  toLsp: (view: EditorView, pos: number) => Position;
  fromLsp: (view: EditorView, p: Position) => number | null;
  wanted: (view: EditorView) => boolean;
  go: (view: EditorView, loc: Location) => void | Promise<void>;
};

const FORMAT = { tabSize: 4, insertSpaces: true };

// A small menu of choices at a position: quick fixes, symbols, callers.
type Choice = { label: string; detail?: string; run: () => void };
const setMenu = StateEffect.define<Tooltip | null>();
const menuField = StateField.define<Tooltip | null>({
  create: () => null,
  update: (tip, tr) => {
    for (const e of tr.effects) if (e.is(setMenu)) return e.value;
    return tr.docChanged ? null : tip;
  },
  provide: (f) => showTooltip.from(f),
});

function menu(view: EditorView, pos: number, title: string, choices: Choice[]) {
  const close = () => {
    view.dispatch({ effects: setMenu.of(null) });
    view.focus();
  };
  const create = () => {
    const dom = document.createElement("div");
    dom.className = "cm-lsp-menu";
    dom.setAttribute("role", "menu");
    const head = document.createElement("div");
    head.className = "cm-lsp-menu-title";
    head.textContent = choices.length ? title : `${title}: none`;
    dom.append(head);
    const buttons = choices.map((c) => {
      const b = document.createElement("button");
      b.type = "button";
      b.setAttribute("role", "menuitem");
      b.textContent = c.label;
      if (c.detail) {
        const d = document.createElement("span");
        d.className = "cm-completionDetail";
        d.textContent = c.detail;
        b.append(d);
      }
      b.onclick = () => {
        close();
        c.run();
      };
      dom.append(b);
      return b;
    });
    dom.onkeydown = (e) => {
      const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === "Escape") close();
      else if (e.key === "ArrowDown") buttons[(at + 1) % buttons.length]?.focus();
      else if (e.key === "ArrowUp") buttons[(at - 1 + buttons.length) % buttons.length]?.focus();
      else return;
      e.preventDefault();
    };
    return { dom, mount: () => (buttons[0] ?? dom).focus() };
  };
  view.dispatch({ effects: setMenu.of({ pos, above: false, create }) });
}

function editsFor(uri: string, edit: WorkspaceEdit | null): TextEdit[] {
  if (!edit) return [];
  if (edit.changes) return edit.changes[uri] ?? [];
  return (edit.documentChanges ?? []).filter((d) => d.textDocument?.uri === uri).flatMap((d) => d.edits ?? []);
}

function apply(lsp: Lsp, view: EditorView, edits: TextEdit[], extra: TransactionSpec = {}) {
  const changes = edits.flatMap((e) => {
    const from = lsp.fromLsp(view, e.range.start);
    const to = lsp.fromLsp(view, e.range.end);
    return from === null || to === null ? [] : [{ from, to, insert: e.newText }];
  });
  if (changes.length) view.dispatch({ changes, ...extra });
}

const flat = (symbols: Symbol[], depth = 0): [Symbol, number][] =>
  symbols.flatMap((s) => [[s, depth] as [Symbol, number], ...flat(s.children ?? [], depth + 1)]);

/** Fetches something for the whole document after edits settle; `show` gets it. */
function onDocument<T>(
  lsp: Lsp, ms: number,
  fetch: (view: EditorView) => Promise<T | null>,
  show: (view: EditorView, got: T) => void,
  enabled: (state: EditorState) => boolean = () => true,
) {
  return ViewPlugin.fromClass(
    class {
      timer = 0;
      asked = 0;
      constructor(readonly view: EditorView) {
        this.schedule(0);
      }
      update(u: ViewUpdate) {
        if (enabled(u.startState) !== enabled(u.state)) this.schedule(0);
        else if (u.docChanged || u.focusChanged) this.schedule(ms);
      }
      schedule(wait: number) {
        clearTimeout(this.timer);
        ++this.asked;
        if (!enabled(this.view.state)) return;
        this.timer = window.setTimeout(() => void this.refresh(), wait);
      }
      async refresh() {
        if (!lsp.wanted(this.view)) return;
        const ask = ++this.asked;
        const doc = this.view.state.doc;
        const got = await fetch(this.view);
        if (got !== null && ask === this.asked && doc === this.view.state.doc) show(this.view, got);
      }
      destroy() {
        ++this.asked;
        clearTimeout(this.timer);
      }
    },
  );
}

export const inlayHints = Facet.define<boolean, boolean>({ combine: (values) => values.includes(true) });
/** The column Format breaks lines at; a `cp.toml [fmt]` would win, but the browser has none. */
export const lineWidth = Facet.define<number, number | undefined>({ combine: (values) => values[0] });

// A drawn chevron: the default `⌄` glyph sits off-centre in most monospace fonts.
function foldMarker(open: boolean): HTMLElement {
  const span = document.createElement("span");
  span.title = open ? "Fold line" : "Unfold line";
  const path = open ? "m6 9 6 6 6-6" : "m9 18 6-6-6-6";
  span.innerHTML = `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${path}"/></svg>`;
  return span;
}

class TypeHint extends WidgetType {
  constructor(readonly label: string) { super(); }
  eq(other: TypeHint) { return other.label === this.label; }
  toDOM() {
    const span = document.createElement("span");
    span.className = "cm-type-hint";
    span.textContent = this.label;
    span.title = `Inferred type${this.label}`;
    return span;
  }
}

function typeHints(lsp: Lsp): Extension {
  const enabled = (state: EditorState) => state.facet(inlayHints);
  const set = StateEffect.define<DecorationSet>();
  const field = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update: (current, tr) => {
      if (!enabled(tr.state)) return Decoration.none;
      if (tr.docChanged) {
        // Retain the last inference while checking, unless its name was edited.
        tr.changes.iterChangedRanges((from, to) => {
          const end = tr.startState.wordAt(to)?.to ?? to;
          current = current.update({
            filterFrom: from, filterTo: end,
            filter: pos => pos < from || pos > end,
          });
        });
        return current.map(tr.changes);
      }
      return tr.effects.find((e) => e.is(set))?.value ?? current;
    },
    provide: (f) => EditorView.decorations.from(f),
  });
  const plugin = onDocument(
    lsp, 250,
    (view) => lsp.request<{ position: Position; label: string }[]>(view, "textDocument/inlayHint", {
      range: { start: lsp.toLsp(view, 0), end: lsp.toLsp(view, view.state.doc.length) },
    }),
    (view, hints) => {
      const widgets = hints.flatMap(({ position, label }) => {
        const pos = lsp.fromLsp(view, position);
        return pos === null ? [] : [Decoration.widget({ widget: new TypeHint(label), side: 1 }).range(pos)];
      });
      view.dispatch({ effects: set.of(Decoration.set(widgets, true)) });
    },
    enabled,
  );
  return [field, plugin, EditorView.theme({
    ".cm-type-hint": {
      color: "var(--muted-foreground)", backgroundColor: "var(--muted)",
      fontSize: "0.9em", borderRadius: "3px", padding: "0 0.18em", userSelect: "none",
    },
  })];
}

/** A decoration set a plugin replaces, mapped through edits until then. */
function decorations() {
  const set = StateEffect.define<DecorationSet>();
  const field = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update: (deco, tr) => {
      for (const e of tr.effects) if (e.is(set)) return e.value;
      return deco.map(tr.changes);
    },
    provide: (f) => EditorView.decorations.from(f),
  });
  return { set, field };
}

/** The extensions, and `link` for a Ctrl+click to try before going to a definition. */
// Each editable view's format command, for a toolbar's Format button.
const formatters = new WeakMap<EditorView, () => void>();

/** Formats `view`'s document as Shift-Alt-F does; false when it has no language server. */
export function formatDocument(view: EditorView): boolean {
  const f = formatters.get(view);
  f?.();
  return !!f;
}

export function lspActions(lsp: Lsp): { extension: Extension; fixes: (view: EditorView, placed: Placed[]) => Placed[] } {
  const at = (view: EditorView, pos = view.state.selection.main.head) => ({ position: lsp.toLsp(view, pos) });
  const span = (view: EditorView, r: Range) => {
    const from = lsp.fromLsp(view, r.start);
    const to = lsp.fromLsp(view, r.end);
    return from === null || to === null ? null : { from, to };
  };

  // The other uses of the name under the cursor, from `textDocument/documentHighlight`.
  const occurrences = decorations();
  const occurrence = Decoration.mark({ class: "cm-lsp-occurrence" });
  const written = Decoration.mark({ class: "cm-lsp-occurrence cm-lsp-written" });
  const highlights = ViewPlugin.fromClass(
    class {
      timer = 0;
      asked = 0;
      constructor(readonly view: EditorView) {}
      update(u: ViewUpdate) {
        if (!u.selectionSet && !u.docChanged) return;
        clearTimeout(this.timer);
        this.timer = window.setTimeout(() => void this.refresh(), 200);
      }
      async refresh() {
        const view = this.view;
        if (!lsp.wanted(view)) return;
        const ask = ++this.asked;
        const pos = view.state.selection.main.head;
        const got = await lsp.request<{ range: Range; kind?: number }[]>(view, "textDocument/documentHighlight", at(view, pos));
        if (ask !== this.asked || pos !== view.state.selection.main.head) return;
        const marks = (got ?? []).flatMap((h) => {
          const s = span(view, h.range);
          return s && s.from < s.to ? [(h.kind === 3 ? written : occurrence).range(s.from, s.to)] : [];
        });
        view.dispatch({ effects: occurrences.set.of(Decoration.set(marks, true)) });
      }
      destroy() {
        clearTimeout(this.timer);
      }
    },
  );

  // Every reference to the name, selected at once (Shift+F12).
  async function references(view: EditorView) {
    const got = await lsp.request<Location[]>(view, "textDocument/references", { ...at(view), context: { includeDeclaration: true } });
    const here = (got ?? []).filter((l) => l.uri === lsp.uri(view)).flatMap((l) => span(view, l.range) ?? []);
    if (!here.length) return;
    const main = view.state.selection.main.head;
    view.dispatch({
      selection: EditorSelection.create(
        here.map((s) => EditorSelection.range(s.from, s.to)),
        Math.max(0, here.findIndex((s) => s.from <= main && main <= s.to)),
      ),
      scrollIntoView: true,
    });
  }

  // F2: rename the name everywhere the server says it is used.
  async function rename(view: EditorView) {
    const prep = await lsp.request<Range | { range: Range; placeholder: string } | { defaultBehavior: boolean }>(view, "textDocument/prepareRename", at(view));
    if (!prep) return;
    const range = "start" in prep ? prep : "range" in prep ? prep.range : null;
    const s = range && span(view, range);
    const placeholder = prep && "placeholder" in prep ? prep.placeholder : s ? view.state.sliceDoc(s.from, s.to) : "";
    const newName = window.prompt("Rename to", placeholder);
    if (!newName || newName === placeholder) return;
    const edit = await lsp.request<WorkspaceEdit>(view, "textDocument/rename", { ...at(view), newName });
    apply(lsp, view, editsFor(lsp.uri(view), edit), { userEvent: "rename" });
  }

  // Ctrl+.: the quick fixes and refactorings for the selection.
  async function codeActions(view: EditorView) {
    const sel = view.state.selection.main;
    const got = await lsp.request<{ title: string; kind?: string; edit?: WorkspaceEdit }[]>(view, "textDocument/codeAction", {
      range: { start: lsp.toLsp(view, sel.from), end: lsp.toLsp(view, sel.to) },
      context: { diagnostics: [] },
    });
    const actions = (got ?? []).filter((a) => editsFor(lsp.uri(view), a.edit ?? null).length);
    menu(view, sel.head, "Quick fixes", actions.map((a) => ({
      label: a.title,
      detail: a.kind,
      run: () => apply(lsp, view, editsFor(lsp.uri(view), a.edit!), { userEvent: "codeAction" }),
    })));
  }

  // Every diagnostic's quick fixes, as buttons on it: the document's actions, each matched to
  // its diagnostic by the index the server publishes as `data`. A button applies only to the
  // text it was computed for; an edit since then brings new diagnostics and new buttons.
  type Action = {
    title: string;
    edit?: WorkspaceEdit;
    diagnostics?: { data?: number }[];
    data?: { preview?: QuickFix["preview"] };
  };
  async function quickFixes(view: EditorView) {
    const doc = view.state.doc;
    const uri = lsp.uri(view);
    const got = await lsp.request<Action[]>(view, "textDocument/codeAction", {
      range: { start: { line: 0, character: 0 }, end: lsp.toLsp(view, doc.length) },
      context: { diagnostics: [], only: ["quickfix"] },
    });
    const of = new Map<number, QuickFix[]>();
    if (view.state.doc !== doc) return of;
    for (const a of got ?? []) {
      const i = a.diagnostics?.[0]?.data;
      const edits = editsFor(uri, a.edit ?? null);
      if (i === undefined || !edits.length) continue;
      const run = () => {
        if (view.state.doc.eq(doc)) apply(lsp, view, edits, { userEvent: "codeAction" });
      };
      of.set(i, [...(of.get(i) ?? []), { title: a.title, preview: a.data?.preview, apply: run }]);
    }
    return of;
  }

  function fixes(view: EditorView, placed: Placed[]): Placed[] {
    if (!lsp.editable || !placed.some((p) => p.diagnostic.data !== undefined)) return placed;
    const actions = quickFixes(view);
    return placed.map((p) => {
      const id = p.diagnostic.data;
      return id === undefined ? p : { ...p, fixes: actions.then((byId) => byId.get(id) ?? []) };
    });
  }

  // Shift+Alt+F: `cpl fmt` on the whole file.
  async function format(view: EditorView) {
    const doc = view.state.doc;
    const width = view.state.facet(lineWidth);
    const options = width === undefined ? FORMAT : { ...FORMAT, "cpl.lineWidth": width };
    const edits = await lsp.request<TextEdit[]>(view, "textDocument/formatting", { options });
    if (view.state.doc !== doc || !formatters.has(view)) return;
    apply(lsp, view, edits ?? [], { userEvent: "format", annotations: isolateHistory.of("full") });
  }

  // Folding where the server says a block is.
  const setFolds = StateEffect.define<Map<number, number>>();
  const foldsField = StateField.define<Map<number, number>>({
    create: () => new Map(),
    update: (folds, tr) => {
      for (const e of tr.effects) if (e.is(setFolds)) return e.value;
      if (!tr.docChanged) return folds;
      // Keep untouched blocks available while the server checks an edit.
      const kept = new Map<number, number>();
      for (const [from, to] of folds) {
        if (!tr.changes.touchesRange(from, to)) {
          kept.set(tr.changes.mapPos(from), tr.changes.mapPos(to));
        }
      }
      return kept;
    },
  });
  const folds = onDocument(
    lsp,
    500,
    (view) => lsp.request<{ startLine: number; endLine: number }[]>(view, "textDocument/foldingRange"),
    (view, got) => {
      const map = new Map<number, number>();
      for (const r of got) {
        const start = lsp.fromLsp(view, { line: r.startLine, character: 0 });
        const end = lsp.fromLsp(view, { line: r.endLine, character: 0 });
        if (start === null || end === null) continue;
        const from = view.state.doc.lineAt(start);
        const to = view.state.doc.lineAt(end);
        if (to.number > from.number) map.set(from.from, to.to);
      }
      view.dispatch({ effects: setFolds.of(map) });
    },
  );
  const fold = foldService.of((state, lineStart, lineEnd) => {
    const end = state.field(foldsField, false)?.get(lineStart);
    return end === undefined ? null : { from: lineEnd, to: end };
  });

  // Ctrl+Shift+O: the file's outline.
  async function outline(view: EditorView) {
    const got = await lsp.request<Symbol[]>(view, "textDocument/documentSymbol");
    menu(view, view.state.selection.main.head, "Symbols", flat(got ?? []).flatMap(([s, depth]) => {
      const r = s.selectionRange ?? s.range ?? s.location?.range;
      return r ? [{ label: `${"  ".repeat(depth)}${s.name}`, detail: s.detail, run: () => void lsp.go(view, { uri: lsp.uri(view), range: r }) }] : [];
    }));
  }
  // What each name is, which the grammar can't know (semanticTokens).
  const tokens = decorations();
  const tokenPlugin = onDocument(
    lsp,
    300,
    async (view) => {
      const caps = await capabilities().catch(() => null);
      if (!caps) return null;
      const legend = (caps.semanticTokensProvider as { legend?: { tokenTypes: string[]; tokenModifiers: string[] } } | undefined)?.legend;
      const got = legend ? await lsp.request<{ data: number[] }>(view, "textDocument/semanticTokens/full") : null;
      return got && legend ? { data: got.data, legend } : null;
    },
    (view, { data, legend }) => {
      const marks: CmRange<Decoration>[] = [];
      let line = 0;
      let character = 0;
      for (let i = 0; i + 4 < data.length; i += 5) {
        line += data[i];
        character = data[i] ? data[i + 1] : character + data[i + 1];
        const from = lsp.fromLsp(view, { line, character });
        if (from === null) continue;
        const to = Math.min(from + data[i + 2], view.state.doc.lineAt(from).to);
        const mods = legend.tokenModifiers.filter((_, bit) => data[i + 4] & (1 << bit));
        const cls = [`cm-sem-${legend.tokenTypes[data[i + 3]]}`, ...mods.map((m) => `cm-sem-${m}`)].join(" ");
        if (to > from) marks.push(Decoration.mark({ class: cls }).range(from, to));
      }
      view.dispatch({ effects: tokens.set.of(Decoration.set(marks, true)) });
    },
  );

  const run = (f: (view: EditorView) => Promise<unknown>) => (view: EditorView) => (void f(view), true);
  const extension = [
    menuField,
    occurrences.field,
    highlights,
    folds,
    foldsField,
    fold,
    // The LSP sends ranges after the edit. At that point neither the
    // viewport nor the syntax tree needs to change to refresh the gutter.
    lsp.editable ? foldGutter({
      markerDOM: foldMarker,
      foldingChanged: ({ startState, state }) => startState.field(foldsField) !== state.field(foldsField),
    }) : [],
    tokens.field,
    tokenPlugin,
    typeHints(lsp),
    // Option can turn F into Ï on macOS. Match the physical key before text insertion.
    lsp.editable ? EditorView.domEventHandlers({
      keydown(event, view) {
        if (event.code !== "KeyF" || !event.altKey || !event.shiftKey || event.metaKey ||
            event.ctrlKey || event.isComposing || event.defaultPrevented) return false;
        if (!event.repeat) void format(view);
        return true;
      },
    }) : [],
    lsp.editable ? EditorState.allowMultipleSelections.of(true) : [],
    lsp.editable
      ? ViewPlugin.define((view) => {
          formatters.set(view, () => void format(view));
          return { destroy: () => formatters.delete(view) };
        })
      : [],
    keymap.of([
      ...foldKeymap,
      { key: "Shift-F12", run: run(references) },
      { key: "Mod-Shift-o", run: run(outline) },
      ...(lsp.editable
        ? [
            { key: "F2", run: run(rename) },
            { key: "Mod-.", run: run(codeActions) },
            { key: "Shift-Alt-f", run: run(format) },
          ]
        : []),
    ]),
    EditorView.theme({
      ".cm-lsp-occurrence": { backgroundColor: "color-mix(in srgb, var(--accent) 60%, transparent)", borderRadius: "2px" },
      ".cm-lsp-written": { outline: "1px solid var(--border)" },
      ".cm-lsp-menu": { display: "flex", flexDirection: "column", padding: "4px", maxHeight: "16rem", overflow: "auto", fontFamily: "var(--font-mono)" },
      ".cm-lsp-menu-title": { color: "var(--muted-foreground)", padding: "2px 6px" },
      ".cm-lsp-menu button": { textAlign: "left", padding: "2px 6px", borderRadius: "4px", whiteSpace: "pre" },
      ".cm-lsp-menu button:hover, .cm-lsp-menu button:focus": { backgroundColor: "var(--accent)", color: "var(--accent-foreground)", outline: "none" },
      ".cm-sem-parameter": { fontStyle: "italic" },
      ".cm-sem-readonly": { fontWeight: "500" },
    }),
  ];
  return { extension, fixes };
}
