import { insertBracket, insertCompletionText, pickedCompletion, type Completion } from "@codemirror/autocomplete";
import { isolateHistory } from "@codemirror/commands";
import { type EditorState, Facet, type TransactionSpec } from "@codemirror/state";

export const methodParentheses = Facet.define<boolean, boolean>({ combine: (values) => values[0] ?? true });

export function completeMethod(
  state: EditorState, option: Completion, from: number, to: number, name: string, callEmpty: boolean,
) {
  const replace = (end: number): TransactionSpec => ({
    ...insertCompletionText(state, name, from, end),
    annotations: [pickedCompletion.of(option), isolateHistory.of("full")],
  });
  const plain = replace(to);
  if (!state.facet(methodParentheses) || state.selection.ranges.length !== 1) return state.update(plain);

  const tail = state.sliceDoc(to, state.doc.lineAt(to).to);
  const open = tail.match(/^[ \t]*\(/);
  const empty = tail.startsWith("()");
  if (open && !empty) {
    return state.update({ ...plain, selection: { anchor: from + name.length + open[0].length } });
  }
  // Use CodeMirror's own closing-bracket marker so ')' skips just this
  // closer, even inside another call. Dispatch the entire edit as one undo.
  const word = empty ? replace(to + 2) : plain;
  const typed = state.update(word);
  const pair = insertBracket(typed.state, "(");
  if (!pair) return state.update(plain);
  return state.update({
    ...word,
    changes: typed.changes.compose(pair.changes),
    effects: pair.effects,
    selection: callEmpty ? { anchor: pair.newSelection.main.head + 1 } : pair.newSelection,
  });
}
