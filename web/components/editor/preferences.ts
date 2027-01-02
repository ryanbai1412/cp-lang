import { emacsStyleKeymap } from '@codemirror/commands';
import { indentUnit } from '@codemirror/language';
import { Compartment, EditorState, type Extension, Facet, Prec } from '@codemirror/state';
import { EditorView, keymap, lineNumbers } from '@codemirror/view';
import { type Settings } from '@/lib/editor-settings';
import { formatDocument, inlayHints, lineWidth } from './lsp-actions';
import { methodParentheses } from './method-completion';

export const presentation = new Compartment();
export const bindings = new Compartment();
export const parameterHints = Facet.define<boolean, boolean>({ combine: (values) => values[0] ?? true });

export function display(settings: Settings): Extension {
  return [
    EditorView.editorAttributes.of({ style: `font-size: ${settings.fontSize}px` }),
    EditorState.tabSize.of(settings.tabWidth),
    indentUnit.of(' '.repeat(settings.tabWidth)),
    settings.wrap ? EditorView.lineWrapping : [],
    settings.numbers ? lineNumbers() : [],
    inlayHints.of(settings.inlayHints),
    lineWidth.of(settings.lineWidth),
    settings.widthGuide ? EditorView.contentAttributes.of({
      style: `--format-width: ${settings.lineWidth}ch`,
      class: 'cm-width-guide',
    }) : [],
    parameterHints.of(settings.parameterHints),
    methodParentheses.of(settings.methodParentheses),
    settings.formatOnSave ? Prec.highest(keymap.of([{
      key: 'Mod-s',
      run: (view) => !view.state.readOnly && formatDocument(view),
    }])) : [],
  ];
}

export async function loadBindings(name: Settings['keymap']): Promise<Extension> {
  switch (name) {
    case 'Vim': return (await import('@replit/codemirror-vim')).vim({ status: true });
    case 'Emacs': return keymap.of(emacsStyleKeymap);
    case 'VS Code': return [];
  }
}
