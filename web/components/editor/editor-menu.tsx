import { EditorView } from '@codemirror/view';
import { ClipboardPaste, Copy, FileCode2, Lightbulb, Pencil, Play, Scissors, Search } from 'lucide-react';
import { createPortal } from 'react-dom';
import { toast } from 'sonner';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuShortcut, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Shortcut } from '@/components/ui/shortcut';
import { runLanguageCommand } from './lsp-actions';

export type MenuPoint = { view: EditorView; x: number; y: number };

export function editorMenuHandlers(show: (point: MenuPoint) => void) {
  return EditorView.domEventHandlers({
    contextmenu(event, view) {
      // Leave touch selection and Shift+right-click to the browser.
      if (event.shiftKey || ('pointerType' in event && event.pointerType === 'touch')) return false;
      const { clientX: x, clientY: y } = event;
      const pos = view.posAtCoords({ x, y });
      if (pos === null) return false;
      if (!view.state.selection.ranges.some(range => range.from <= pos && pos <= range.to)) {
        view.dispatch({ selection: { anchor: pos } });
      }
      show({ view, x, y });
      return true;
    },
    keydown(event, view) {
      if (event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) return false;
      const caret = view.coordsAtPos(view.state.selection.main.head);
      if (!caret) return false;
      show({ view, x: caret.left, y: caret.bottom });
      return true;
    },
  });
}

async function clipboard(view: EditorView, operation: 'Cut' | 'Copy' | 'Paste') {
  const { doc, selection } = view.state;
  let insert = '';
  try {
    if (operation === 'Paste') {
      insert = await navigator.clipboard.readText();
      if (!insert) return;
    } else {
      const text = selection.ranges.map(range => doc.sliceString(range.from, range.to)).join('\n');
      await navigator.clipboard.writeText(text);
      if (operation === 'Copy') return;
    }
  } catch {
    toast.error('Clipboard access unavailable. Use the keyboard shortcut or Shift+right-click.');
    return;
  }
  // A permission prompt may outlive the current tab or selection.
  if (!view.dom.isConnected || view.state.doc !== doc || !selection.eq(view.state.selection)) return;
  view.dispatch(view.state.replaceSelection(insert), {
    userEvent: operation === 'Paste' ? 'input.paste' : 'delete.cut', scrollIntoView: true,
  });
}

export function EditorMenu({ point, close, live, run }: {
  point: MenuPoint; close: () => void; live: boolean; run?: () => void;
}) {
  const { view, x, y } = point;
  const empty = view.state.selection.ranges.every(range => range.empty);
  function item(Icon: typeof Copy, label: string, combo: string, action: () => void, disabled = false) {
    return <DropdownMenuItem disabled={disabled} onSelect={action}>
      <Icon />{label}<DropdownMenuShortcut aria-hidden><Shortcut combo={combo} /></DropdownMenuShortcut>
    </DropdownMenuItem>;
  }
  return createPortal(<DropdownMenu open onOpenChange={open => { if (!open) close(); }}>
    <DropdownMenuTrigger asChild>
      <span aria-hidden style={{ position: 'fixed', left: x, top: y }} />
    </DropdownMenuTrigger>
    <DropdownMenuContent align="start" onCloseAutoFocus={event => {
      event.preventDefault();
      if (view.dom.isConnected) view.focus();
    }}>
      {live && <>
        {item(Pencil, 'Rename symbol', 'F2', () => runLanguageCommand(view, 'rename'))}
        {item(Search, 'Find references', 'Shift+F12', () => runLanguageCommand(view, 'references'))}
        {item(Lightbulb, 'Quick fixes', 'Mod+.', () => runLanguageCommand(view, 'codeActions'))}
        <DropdownMenuSeparator />
      </>}
      {item(Scissors, 'Cut', 'Mod+X', () => void clipboard(view, 'Cut'), empty)}
      {item(Copy, 'Copy', 'Mod+C', () => void clipboard(view, 'Copy'), empty)}
      {item(ClipboardPaste, 'Paste', 'Mod+V', () => void clipboard(view, 'Paste'))}
      {(live || run) && <DropdownMenuSeparator />}
      {live && item(FileCode2, 'Format', 'Shift+Alt+F', () => runLanguageCommand(view, 'format'))}
      {run && item(Play, 'Run', 'Mod+Enter', () => run())}
    </DropdownMenuContent>
  </DropdownMenu>, document.body);
}
