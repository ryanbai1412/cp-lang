'use client';

import { closeBrackets, closeBracketsKeymap } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import { bracketMatching, HighlightStyle, indentOnInput, indentUnit, syntaxHighlighting } from '@codemirror/language';
import { blockIndent, typedIndent } from './indent';
import { type Diagnostic as CmDiagnostic, lintGutter, setDiagnostics } from '@codemirror/lint';
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
import { EditorState } from '@codemirror/state';
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from '@codemirror/view';
import { tags as t } from '@lezer/highlight';
import { type MutableRefObject, useEffect, useRef } from 'react';
import { severity } from '@/lib/cpl';
import type { Placed } from '@/lib/lsp';
import { cn } from '@/lib/utils';
import { cpLanguage } from './cp-language';
import { intelligence } from './intelligence';
import { formatDocument } from './lsp-actions';

const highlight = HighlightStyle.define([
  { tag: t.keyword, color: 'var(--cp-keyword)' },
  { tag: [t.atom, t.bool], color: 'var(--cp-atom)' },
  { tag: t.number, color: 'var(--cp-number)' },
  { tag: t.string, color: 'var(--cp-string)' },
  { tag: t.comment, color: 'var(--muted-foreground)', fontStyle: 'italic' },
  { tag: t.meta, color: 'var(--cp-meta)' },
  { tag: t.typeName, color: 'var(--cp-type)' },
  { tag: t.function(t.variableName), color: 'var(--cp-function)' },
  { tag: t.operator, color: 'var(--cp-operator)' },
]);

const theme = EditorView.theme({
  '&': { fontSize: '13px', backgroundColor: 'transparent', height: '100%' },
  '.cm-content': { fontFamily: 'var(--font-mono)', padding: '12px 0', caretColor: 'var(--cp-cursor)' },
  // drawSelection draws its own cursor, black unless told: invisible on the dark theme.
  '.cm-cursor, .cm-dropCursor': { borderLeft: '2px solid var(--cp-cursor)' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.6' },
  '.cm-gutters': { backgroundColor: 'transparent', border: 'none', color: 'var(--muted-foreground)' },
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
        source: d.code,
        message: d.message,
        actions: [
          ...(fixes ?? []).map((f) => ({ name: f.title, apply: f.apply })),
          ...(/^[EWR]\d{4}$/.test(d.code) ? [{ name: 'Why?', apply: () => window.open(`/errors/${d.code}`, '_blank', 'noopener') }] : []),
        ],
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
}

export function CodeEditor({ value, onChange, onRun, readOnly, live = true, className, minHeight, checkOnLoad = false, prefix = '', label, formatRef }: CodeEditorProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const callbacks = useRef({ onChange, onRun });
  callbacks.current = { onChange, onRun };

  useEffect(() => {
    const state = EditorState.create({
      doc: value,
      extensions: [
        lineNumbers(),
        highlightActiveLineGutter(),
        highlightActiveLine(),
        drawSelection(),
        // VS Code's multi-cursor: Alt-click adds a cursor, Mod-d the next match (searchKeymap).
        EditorState.allowMultipleSelections.of(true),
        EditorView.clickAddsSelectionRange.of((e) => e.altKey),
        highlightSelectionMatches(),
        history(),
        bracketMatching(),
        indentUnit.of('    '),
        blockIndent,
        typedIndent,
        indentOnInput(),
        closeBrackets(),
        cpLanguage,
        syntaxHighlighting(highlight),
        theme,
        EditorState.readOnly.of(!!readOnly),
        EditorView.contentAttributes.of({ tabindex: '0', 'aria-label': label ?? (readOnly ? 'CP Lang example' : 'CP Lang source') }),
        keymap.of([
          { key: 'Mod-Enter', run: () => (callbacks.current.onRun?.(), true) },
          indentWithTab,
          ...closeBracketsKeymap,
          ...defaultKeymap,
          ...historyKeymap,
          ...searchKeymap,
        ]),
        ...(live && !readOnly ? [lintGutter()] : []),
        ...(live ? [intelligence(prefix, !readOnly, readOnly ? null : { show: showDiagnostics, onLoad: checkOnLoad })] : []),
        EditorView.updateListener.of((u) => {
          if (u.docChanged) callbacks.current.onChange?.(u.state.doc.toString());
        }),
        minHeight ? EditorView.theme({ '.cm-content, .cm-gutter': { minHeight } }) : [],
      ],
    });
    const v = new EditorView({ state, parent: host.current! });
    view.current = v;
    if (formatRef) formatRef.current = () => formatDocument(v);
    return () => {
      if (formatRef?.current) formatRef.current = null;
      v.destroy();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [readOnly, live, checkOnLoad, prefix]);

  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
    }
  }, [value]);

  return <div ref={host} className={cn('overflow-auto', className)} />;
}
