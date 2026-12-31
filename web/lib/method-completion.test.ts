import { closeBrackets, insertBracket, pickedCompletion } from '@codemirror/autocomplete';
import { EditorSelection, EditorState } from '@codemirror/state';
import { expect, test } from 'vitest';
import { completeMethod, methodParentheses } from '../components/editor/method-completion';

function complete(source: string, name: string, empty: boolean, enabled = true) {
  const to = source.indexOf('|');
  const state = EditorState.create({
    doc: source.replace('|', ''), selection: { anchor: to },
    extensions: [closeBrackets(), methodParentheses.of(enabled)],
  });
  const option = { label: name };
  const edit = completeMethod(state, option, source.lastIndexOf('.', to) + 1, to, name, empty);
  expect(edit.annotation(pickedCompletion)).toBe(option);
  return edit.state;
}

function caret(state: EditorState) {
  const pos = state.selection.main.head;
  return state.sliceDoc(0, pos) + '|' + state.sliceDoc(pos);
}

test.each(['xs.pus|', 'xs.pus|()', 'xs.push_b|'])('the generated closer is skippable at %s', (source) => {
  const state = complete(source, 'push', false);
  expect(caret(state)).toBe('xs.push(|)');
  const arg = state.update(state.replaceSelection('12')).state;
  expect(caret(insertBracket(arg, ')')!.state)).toBe('xs.push(12)|');
});

test('only the generated closer in a nested call is skippable', () => {
  const state = complete('outer(xs.pu|)', 'push', false);
  const after = insertBracket(state, ')')!.state;
  expect(caret(after)).toBe('outer(xs.push()|)');
  expect(insertBracket(after, ')')).toBeNull();
});

test('existing arguments, empty calls and opt-out', () => {
  expect(caret(complete('xs.pus|(42)', 'push', false))).toBe('xs.push(|42)');
  expect(caret(complete('xs.so|()', 'sort', true))).toBe('xs.sort()|');
  expect(caret(complete('xs.so|', 'sort', true))).toBe('xs.sort()|');
  expect(caret(complete('xs.so|', 'sort', true, false))).toBe('xs.sort|');
});

test('multiple cursors keep CodeMirror’s normal prefix replacement', () => {
  const state = EditorState.create({
    doc: 'a.pu\nb.pu',
    selection: EditorSelection.create([EditorSelection.cursor(4), EditorSelection.cursor(9)]),
    extensions: [closeBrackets(), EditorState.allowMultipleSelections.of(true)],
  });
  const edit = completeMethod(state, { label: 'push' }, 2, 4, 'push', false);
  expect(edit.newDoc.toString()).toBe('a.push\nb.push');
  expect(edit.newSelection.ranges.map((r) => r.head)).toEqual([6, 13]);
});
