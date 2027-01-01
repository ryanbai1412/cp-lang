import { type IndentContext, indentService, StringStream } from '@codemirror/language';
import { countColumn, EditorState, StateEffect, StateField, Transaction } from '@codemirror/state';
import { cpParser } from './cp-language';

// Use the editor's lexer so a comment can follow an opener, but a marker
// inside a comment or an unfinished string never opens a block.
function opensBlock(text: string, cx: IndentContext) {
  const opener = /(:|=>|⇒|[([{])$/;
  if (!text.includes('//') && !text.includes('"') && !text.includes("'")) return opener.test(text.trimEnd());
  const stream = new StringStream(text, cx.state.tabSize, cx.unit);
  const state = cpParser.startState!(cx.unit);
  let opens = false;
  while (!stream.eol()) {
    const tag = cpParser.token(stream, state);
    if (tag === 'comment') break;
    if (stream.current().trim()) opens = tag !== 'string' && tag !== 'escape' && opener.test(text.slice(0, stream.pos));
    stream.start = stream.pos;
  }
  return opens;
}

export const blockIndent = indentService.of((cx, pos) => {
  const rest = cx.textAfterPos(pos).trimStart();
  let line = cx.lineAt(pos, -1);
  let text = line.text.slice(0, pos - line.from);
  // Enter on a blank line carries the column the user chose with
  // Backspace, Shift-Tab or Tab. Reindenting an existing line (e.g. else)
  // still needs the previous statement.
  if (cx.simulatedBreak === pos && !cx.state.doc.lineAt(pos).text.trim()) return cx.countColumn(text);
  while (!text.trim() && line.from > 0) {
    line = cx.lineAt(line.from - 1, -1);
    text = line.text;
  }
  const base = cx.countColumn(text, text.search(/\S|$/));
  const opens = opensBlock(text, cx);
  if (/^(elif|else)\b/.test(rest)) {
    // A one-line branch has no indented body to back out of.
    if (opens || /^\s*(if|elif)\b/.test(text)) return base;
    return Math.max(0, base - cx.unit);
  }
  if (opens) return base + cx.unit;
  return /^[ \t]*(return|break|continue)\b/.test(text) ? Math.max(0, base - cx.unit) : base;
});

const typedOwn = StateEffect.define<null>();

// Follow a contiguous run of manually indented lines through its first
// unindented line. A new block needs its first child, so it starts fresh.
const typesOwnIndent = StateField.define<boolean>({
  create: () => false,
  update(value, tr) {
    if (tr.effects.some((e) => e.is(typedOwn))) return true;
    if (!value) return false;
    if (!tr.docChanged) return !tr.selection;
    if (tr.isUserEvent('input.type')) return !tr.startState.field(autoIndented);
    if (tr.annotation(Transaction.userEvent) !== 'input') return false;
    const before = tr.startState.doc.lineAt(tr.startState.selection.main.head);
    const after = tr.newDoc.lineAt(tr.newSelection.main.head);
    if (!before.text.trim()) return false;
    const tabSize = tr.startState.tabSize;
    const base = countColumn(before.text, tabSize, before.text.search(/\S|$/));
    const indent = countColumn(after.text, tabSize, tr.newSelection.main.head - after.from);
    return indent <= base;
  },
});

// Set by Enter's auto-indent; cleared by any other edit or cursor move.
const autoIndented = StateField.define<boolean>({
  create: () => false,
  update(value, tr) {
    if (!tr.docChanged) return tr.selection ? false : value;
    let inserted = '';
    tr.changes.iterChanges((_fa, _ta, _fb, _tb, text) => (inserted += text.toString()));
    return tr.isUserEvent('input') && /\n[ \t]*$/.test(inserted);
  },
});

// Indentation typed or pasted right after Enter replaces Enter's auto-indent
// rather than adding to it, so code typed with its own indentation lands where
// it was written, including the unindented line after a block. Tab still adds
// a level.
export const typedIndent = [
  autoIndented,
  typesOwnIndent,
  EditorState.transactionFilter.of((tr) => {
    if (!tr.docChanged || !tr.startState.field(autoIndented)) return tr;
    if (!tr.isUserEvent('input.type') && !tr.isUserEvent('input.paste')) return tr;
    const sel = tr.startState.selection.main;
    const line = tr.startState.doc.lineAt(sel.head);
    if (!sel.empty || sel.head !== line.to || line.text.trim()) return tr;
    let text = '';
    let atCursor = true;
    tr.changes.iterChanges((from, to, _fb, _tb, ins) => {
      atCursor &&= from === sel.head && to === sel.head;
      text += ins.toString();
    });
    const indented = /^[ \t]/.test(text);
    if (!atCursor || !text || (!indented && !(tr.startState.field(typesOwnIndent) && line.length))) return tr;
    return {
      changes: { from: line.from, to: line.to, insert: text },
      selection: { anchor: line.from + text.length },
      effects: indented && tr.isUserEvent('input.type') ? typedOwn.of(null) : [],
      userEvent: tr.annotation(Transaction.userEvent),
      scrollIntoView: true,
    };
  }),
];
