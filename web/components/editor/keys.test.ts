import { createRequire } from 'node:module';
import { closeBrackets, deleteBracketPair, insertBracket } from '@codemirror/autocomplete';
import { insertNewlineAndIndent } from '@codemirror/commands';
import { indentUnit } from '@codemirror/language';
import { EditorState, findClusterBreak, type Transaction } from '@codemirror/state';
import { expect, it } from 'vitest';
import { cpLanguage } from './cp-language';
import { blockIndent, typedIndent } from './indent';

type Marked = { text: string; at: number };
type Row = { cell: string; rule: string; start: Marked; keys: string[]; then: Marked; popup: 'none' };
const fixtures = createRequire(import.meta.url)('../../../tests/keys/cases.cjs') as {
  cases(): Row[];
  parse(source: string): Row[];
  serialize(rows: Row[]): string;
};
const cases = fixtures.cases();

it('round trips key cases with all whitespace, rejecting ambiguous expectations', () => {
  expect(fixtures.parse(fixtures.serialize(cases))).toEqual(cases);
  const example = cases.find(c => c.cell === 'enter/function')!;
  const row = fixtures.serialize([example]);
  expect(fixtures.parse(row.replaceAll('\n', '\r\n'))).toEqual([example]);
  for (const invalid of [
    '', row + row, row + row.replace('enter/function', 'enter/copy'),
    row.replace('‸', ''), row.replace('‸', '‸‸'),
    row.replace('Enter', 'Entor'), row.replace('none', 'unknown'),
    row.replace('indent.block', ' '), row.replace('enter/function', '/'), `${row}junk`,
  ]) {
    expect(() => fixtures.parse(invalid)).toThrow();
  }
});

for (const row of cases) {
  it(`${row.rule}: ${row.cell}`, () => {
    let state = EditorState.create({
      doc: row.start.text,
      selection: { anchor: row.start.at },
      extensions: [cpLanguage, closeBrackets(), indentUnit.of('    '), blockIndent, typedIndent],
    });
    const dispatch = (tr: Transaction) => { state = tr.state; };
    for (const key of row.keys) {
      const view = { state, dispatch };
      if (key === 'Enter') {
        expect(insertNewlineAndIndent(view)).toBe(true);
      } else if (key === 'Backspace') {
        if (!deleteBracketPair(view)) {
          const to = state.selection.main.head;
          const from = findClusterBreak(state.doc.toString(), to, false);
          dispatch(state.update({ changes: { from, to } }));
        }
      } else {
        dispatch(insertBracket(state, key) ?? state.update(state.replaceSelection(key), { userEvent: 'input.type' }));
      }
    }
    expect(state.selection.main.empty).toBe(true);
    expect({ text: state.doc.toString(), at: state.selection.main.head }).toEqual(row.then);
  });
}
