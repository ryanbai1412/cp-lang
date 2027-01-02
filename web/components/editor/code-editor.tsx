'use client';

import { closeBrackets, closeBracketsKeymap } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyField, historyKeymap, indentWithTab, toggleComment } from '@codemirror/commands';
import { bracketMatching, foldedRanges, indentOnInput, syntaxHighlighting, unfoldEffect } from '@codemirror/language';
import { editorMenuHandlers, EditorMenu, type MenuPoint } from './editor-menu';
import { findPanel } from './find';
import { blockIndent, typedIndent } from './indent';
import { diagnosticCard, diagnosticCardTheme } from './diagnostic-card';
import { type Diagnostic as CmDiagnostic, lintGutter, setDiagnostics } from '@codemirror/lint';
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
import { Annotation, countColumn, EditorState, findColumn, type StateCommand, StateEffect, StateField } from '@codemirror/state';
import {
  Decoration,
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
} from '@codemirror/view';
import { type MutableRefObject, type ReactNode, useContext, useEffect, useRef, useState } from 'react';
import { DraftContext } from '@/lib/draft';
import { useEditorSettings } from '@/lib/editor-settings';
import { bindings, display, loadBindings, presentation } from './preferences';
import { severity } from '@/lib/cpl';
import type { Placed } from '@/lib/lsp';
import { cn } from '@/lib/utils';
import { cpHighlight, cpLanguage } from './cp-language';
import { intelligence } from './intelligence';
import { formatDocument } from './lsp-actions';
import { captureReport, registerReport, type ReportContext } from './report';
import { ReportDialog } from './report-dialog';

const showLine = StateEffect.define<number | undefined>();
const marker = Decoration.line({ class: 'cm-recordedLine' });
const recordedLine = StateField.define({
  create: () => Decoration.none,
  update(value, transaction) {
    for (const effect of transaction.effects) {
      if (effect.is(showLine)) {
        return effect.value === undefined ? Decoration.none : Decoration.set([marker.range(effect.value)]);
      }
    }
    return transaction.docChanged ? Decoration.none : value;
  },
  provide: field => EditorView.decorations.from(field),
});

const commentAndAdvance: StateCommand = ({ state, dispatch }) => {
  const { main, ranges } = state.selection;
  const line = state.doc.lineAt(main.head);
  if (!main.empty || ranges.length > 1 || line.number === state.doc.lines) return false;

  // Use the column before toggling so repeated presses don't drift by the width of "// ".
  const column = countColumn(line.text, state.tabSize, main.head - line.from);
  return toggleComment({
    state,
    dispatch(tr) {
      const next = tr.newDoc.line(line.number + 1);
      const anchor = next.from + findColumn(next.text, column, state.tabSize);
      dispatch(state.update(tr, { sequential: true, selection: { anchor }, scrollIntoView: true }));
    },
  });
};

const theme = EditorView.theme({
  ...diagnosticCardTheme,
  '&': { backgroundColor: 'transparent', height: '100%', isolation: 'isolate' },
  '.cm-panels': {
    backgroundColor: 'var(--card)', color: 'var(--foreground)', borderColor: 'var(--border)',
    containerType: 'inline-size', fontFamily: 'var(--font-sans)', fontSize: '13px',
  },
  '.cm-panel .cm-textfield, .cm-panel .cm-button': {
    background: 'var(--background)', color: 'var(--foreground)', border: '1px solid var(--input)',
    borderRadius: '6px', padding: '4px 9px', minHeight: '30px', fontSize: 'inherit',
  },
  '.cm-panel .cm-textfield': { fontFamily: 'var(--font-mono)', caretColor: 'var(--cp-cursor)' },
  '.cm-panel .cm-textfield::placeholder': { color: 'var(--muted-foreground)' },
  '.cm-panel button': { cursor: 'pointer' },
  '.cm-panel .cm-button': { background: 'var(--secondary)', fontWeight: '500' },
  '.cm-panel .cm-button:hover, .cm-panel .cm-button:active': {
    background: 'color-mix(in oklab, var(--foreground) 12%, var(--secondary))',
  },
  '.cm-panel :focus-visible': { outline: '2px solid var(--cp-cursor)', outlineOffset: '1px' },
  '.cm-panel.cm-search': {
    padding: '5px 8px',
    '& input, & button': { margin: 0 },
    '& [name=close]': { position: 'static', backgroundColor: 'transparent' },
    '& [name=close]:hover': { backgroundColor: 'var(--accent)' },
  },
  '@container (max-width: 21rem)': {
    '.cm-search [role=status]': { position: 'absolute', width: '1px', overflow: 'hidden', clipPath: 'inset(50%)' },
  },
  '.cm-content .cm-searchMatch': { backgroundColor: 'color-mix(in oklab, var(--cp-type) 22%, transparent)' },
  '.cm-content .cm-searchMatch-selected': { backgroundColor: 'var(--cp-selection)', outline: '1px solid var(--cp-cursor)' },
  '.cm-vim-panel': { fontFamily: 'var(--font-mono)' },
  '.cm-content': { fontFamily: 'var(--font-mono)', padding: '12px 0', caretColor: 'var(--cp-cursor)' },
  '.cm-content.cm-width-guide': {
    '--line-inset': '6px',
    '--guide-color': 'color-mix(in oklab, var(--foreground) 30%, transparent)',
    background: 'linear-gradient(var(--guide-color), var(--guide-color)) calc(var(--line-inset) + var(--format-width)) 0 / 1px 100% no-repeat',
    '& .cm-line': { paddingLeft: 'var(--line-inset)' },
  },
  // drawSelection draws its own cursor, black unless told: invisible on the dark theme.
  '.cm-cursor, .cm-dropCursor': { borderLeft: '2px solid var(--cp-cursor)' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.6' },
  '.cm-gutters': {
    backgroundColor: 'var(--card)', color: 'var(--muted-foreground)',
    border: 'none', borderRight: '1px solid var(--border)',
  },
  '.cm-foldGutter span': {
    display: 'inline-flex', alignItems: 'center', justifyContent: 'center', width: '1.3em', height: '1.3em',
    verticalAlign: 'middle', borderRadius: '4px', cursor: 'pointer',
    '&:hover': { backgroundColor: 'var(--accent)', color: 'var(--accent-foreground)' },
  },
  '.cm-foldPlaceholder': { backgroundColor: 'var(--muted)', borderColor: 'var(--border)', color: 'var(--foreground)' },
  '.cm-content .cm-recordedLine': {
    backgroundColor: 'color-mix(in oklab, var(--cp-type) 15%, transparent)',
    boxShadow: 'inset 3px 0 var(--cp-type)',
  },
  '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'color-mix(in oklab, var(--muted) 60%, transparent)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': {
    backgroundColor: 'var(--cp-selection) !important',
  },
});

// An empty span (`expected a value after +` at the end of a line) would mark
// nothing to hover, so it covers the character after it, or before it at a line end.
function span(from: number, to: number, text: string): { from: number; to: number } {
  from = Math.min(from, text.length);
  to = Math.min(Math.max(to, from), text.length);
  if (from < to) return { from, to };
  if (from < text.length && text[from] !== '\n') return { from, to: from + 1 };
  if (from > 0 && text[from - 1] !== '\n') return { from: from - 1, to: from };
  return { from, to };
}

/** The server's diagnostics as the editor shows them; `head` is the hidden prefix's length. */
export function toCmDiagnostics(placed: Placed[], text: string, head = 0): CmDiagnostic[] {
  return placed
    .filter((p) => p.from >= head)
    .map(({ from, to, diagnostic: d, fixes }) => {
      const s = severity(d);
      return {
        ...span(from - head, to - head, text),
        severity: s === 'note' ? 'info' : s,
        message: d.message,
        renderMessage: () => diagnosticCard(d, fixes),
      };
    });
}

/** Shows pushed diagnostics in `view`, the editor's text following `prefix` in the document. */
const showDiagnostics = (view: EditorView, placed: Placed[], head: number) =>
  view.dispatch(setDiagnostics(view.state, toCmDiagnostics(placed, view.state.doc.toString(), head)));

export interface CodeEditorProps {
  value: string;
  onChange?: (value: string) => void;
  onRun?: () => void;
  readOnly?: boolean;
  live?: boolean;
  className?: string;
  minHeight?: string;
  /** Check the initial text at once, loading the compiler; otherwise wait for an edit or a run. */
  checkOnLoad?: boolean;
  /** Code run before `value`, checked with it but not shown. */
  prefix?: string;
  /** What the editor holds, for screen readers (site/R14). */
  label?: string;
  /** Set to this editor's Format command (Shift-Alt-F) while it is mounted. */
  formatRef?: MutableRefObject<(() => boolean) | null>;
  recorded?: number;
  navigateRef?: MutableRefObject<((pos: number, insert?: string) => void) | null>;
  reportRef?: MutableRefObject<(() => void) | null>;
  reportContext?: ReportContext;
}

// Applying a restored or synced value must not produce a fresh local edit.
const externalValue = Annotation.define<boolean>();

export function CodeEditor({ value, onChange, onRun, readOnly, live = true, className, minHeight, checkOnLoad = false, prefix = '', label, formatRef, recorded, navigateRef, reportRef, reportContext }: CodeEditorProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const [menu, setMenu] = useState<MenuPoint>();
  const { values } = useEditorSettings();
  const draft = useContext(DraftContext);
  const session = formatRef ? draft?.session : undefined;
  const [find, setFind] = useState<ReactNode>(null);
  const [keyError, setKeyError] = useState(false);
  const [retry, setRetry] = useState(0);
  const [report, setReport] = useState<string>();
  const callbacks = useRef({ onChange, onRun, values, reportContext });
  callbacks.current = { onChange, onRun, values, reportContext };

  useEffect(() => {
    const config = {
      extensions: [
        presentation.of(display(values)),
        !readOnly && draft ? editorMenuHandlers(setMenu) : [],
        recordedLine,
        bindings.of([]),
        highlightActiveLineGutter(),
        highlightActiveLine(),
        drawSelection(),
        // VS Code's multi-cursor: Alt-click adds a cursor, Mod-d the next match (searchKeymap).
        EditorState.allowMultipleSelections.of(true),
        EditorView.clickAddsSelectionRange.of((e) => e.altKey),
        findPanel(setFind),
        highlightSelectionMatches(),
        history(),
        bracketMatching(),
        blockIndent,
        typedIndent,
        indentOnInput(),
        closeBrackets(),
        cpLanguage,
        syntaxHighlighting(cpHighlight),
        theme,
        EditorState.readOnly.of(!!readOnly),
        EditorView.contentAttributes.of({ tabindex: '0', 'aria-label': label ?? (readOnly ? 'CP Lang example' : 'CP Lang source') }),
        keymap.of([
          { key: 'Mod-Enter', run: () => (callbacks.current.onRun?.(), true) },
          { key: 'Mod-/', run: commentAndAdvance },
          indentWithTab,
          ...closeBracketsKeymap,
          ...defaultKeymap,
          ...historyKeymap,
          ...searchKeymap,
        ]),
        ...(live && !readOnly ? [lintGutter()] : []),
        ...(live ? [intelligence(prefix, !readOnly, readOnly ? null : { show: showDiagnostics, onLoad: checkOnLoad })] : []),
        EditorView.updateListener.of((u) => {
          if (u.docChanged && !u.transactions.some(t => t.annotation(externalValue)))
            callbacks.current.onChange?.(u.state.doc.toString());
        }),
        minHeight ? EditorView.theme({ '.cm-content, .cm-gutter': { minHeight } }) : [],
      ],
    };
    const saved = session?.editor;
    const fields = { history: historyField };
    const state = saved && saved.json.doc === value
      ? EditorState.fromJSON(saved.json, config, fields)
      : EditorState.create({ ...config, doc: value });
    const v = new EditorView({ state, parent: host.current! });
    if (saved) v.scrollDOM.scrollTop = saved.top;
    view.current = v;
    const capture = () => {
      const { values, reportContext } = callbacks.current;
      setReport(captureReport(v, values, prefix, reportContext));
    };
    const detach = registerReport(v, capture);
    if (navigateRef) navigateRef.current = (pos, insert) => {
      const marker = insert?.indexOf('todo') ?? -1;
      const anchor = marker >= 0 ? pos + marker : pos;
      v.dispatch({
        changes: insert ? { from: pos, insert } : undefined,
        selection: { anchor, head: marker >= 0 ? anchor + 4 : anchor },
        scrollIntoView: true,
      });
      v.focus();
    };
    if (reportRef) reportRef.current = capture;
    if (formatRef) formatRef.current = () => {
      v.focus();
      return formatDocument(v);
    };
    return () => {
      if (formatRef?.current) formatRef.current = null;
      if (navigateRef) navigateRef.current = null;
      if (reportRef) reportRef.current = null;
      detach();
      view.current = null;
      if (session) session.editor = { json: v.state.toJSON(fields), top: v.scrollDOM.scrollTop };
      v.destroy();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [readOnly, live, checkOnLoad, prefix]);

  useEffect(() => {
    view.current?.dispatch({ effects: presentation.reconfigure(display(values)) });
  }, [values]);

  useEffect(() => {
    const v = view.current!;
    let active = true;
    setKeyError(false);
    loadBindings(values.keymap).then((extension) => {
      if (active) v.dispatch({ effects: bindings.reconfigure(extension) });
    }, () => {
      if (!active) return;
      v.dispatch({ effects: bindings.reconfigure([]) });
      setKeyError(true);
    });
    return () => { active = false; };
  }, [values.keymap, retry, readOnly, live, checkOnLoad, prefix]);

  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value }, annotations: externalValue.of(true) });
    }
  }, [value]);

  useEffect(() => {
    const v = view.current;
    if (!v) return;
    if (!recorded || recorded > v.state.doc.lines) {
      if (v.state.field(recordedLine).size) v.dispatch({ effects: showLine.of(undefined) });
      return;
    }
    const { from } = v.state.doc.line(recorded);
    // Reveal the recorded line without moving the caret or opening unrelated folds.
    const effects: StateEffect<unknown>[] = [showLine.of(from), EditorView.scrollIntoView(from)];
    foldedRanges(v.state).between(from, from, (start, end) => {
      if (start < from && from <= end) effects.push(unfoldEffect.of({ from: start, to: end }));
    });
    v.dispatch({ effects });
  }, [recorded]);

  return <>
    {keyError && <p role="status" className="p-2 text-sm">
      Could not load {values.keymap}. Using default keys.{' '}
      <button type="button" className="underline" onClick={() => setRetry((n) => n + 1)}>Retry</button>
    </p>}
    <div ref={host} className={cn('overflow-auto', className)} />
    {menu && menu.view === view.current && <EditorMenu point={menu} close={() => setMenu(undefined)} live={live} run={onRun} />}
    {find}
    {report && <ReportDialog snapshot={report} close={() => setReport(undefined)} restore={() => view.current?.focus()} />}
  </>;
}
