import { useEffect, useEffectEvent, useRef, useState, type ReactNode } from 'react';
import { BookOpen, Bookmark, ChevronDown, ExternalLink, FileCode2, History, Info, Pencil, Link2, Plus, X } from 'lucide-react';
import { toast } from 'sonner';
import { Hint } from '@/components/hint';
import { Button } from '@/components/ui/button';
import { ContextActions, DropdownMenuItem, DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { DraftContext } from '@/lib/draft';
import { ancestors, mark } from '@/lib/workspace';
import { Explorer } from './explorer';
import { LibraryDialog, type Action, type Command } from './library-dialog';
import type { Workspace } from './use-library';

export function Workbench({ ws, wide, sidebar, toggle, children }: {
  ws: Workspace; wide: boolean; sidebar: boolean; toggle: (value: boolean) => void; children: ReactNode;
}) {
  const [action, show] = useState<Action>();
  const { items, file, draft, save } = ws;
  const tabs = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const strip = tabs.current;
    const active = strip?.querySelector<HTMLElement>('[aria-pressed=true]')?.parentElement;
    if (!strip || !active) return;
    const bounds = strip.getBoundingClientRect();
    const tab = active.getBoundingClientRect();
    if (tab.left < bounds.left) strip.scrollLeft += tab.left - bounds.left;
    else if (tab.right > bounds.right) strip.scrollLeft += tab.right - bounds.right;
  }, [file?.id, file?.problem, sidebar, wide]);
  const linked = file && items[file.problem];
  const problem = linked?.kind === 'problem' ? linked : undefined;
  const hide = () => { if (!wide) toggle(false); };
  const temporary = file && ws.examples[file.id];
  const visible = ws.tabs.filter(id => ws.examples[id] || items[id]?.kind === 'file' && !items[id].trashed);
  const commands: Command[] = [];
  function command(name: string, run: () => void, shortcut?: string) {
    commands.push({ name, shortcut, run: () => { show(undefined); run(); } });
  }
  command('Keyboard shortcuts', () => show({ title: 'Keyboard shortcuts' }));
  command('Quick open', () => show({ title: 'Quick open' }), 'Mod+P');
  command('New file', () => show({ title: 'New file', parent: ws.parent }), 'Mod+Alt+N');
  command('New folder', () => show({ title: 'New folder', parent: ws.parent }), 'Mod+Alt+Shift+N');
  command('New contest', () => show({ title: 'New contest' }));
  command('Save problem', () => show({ title: 'Save problem' }));
  command('Toggle workspace', () => toggle(!sidebar), 'Mod+B');
  if (file) {
    command('Close tab', () => ws.close(file.id), 'Mod+Alt+W');
    if (visible.length > 1) {
      const index = visible.indexOf(file.id);
      command('Next tab', () => ws.open(visible[(index + 1) % visible.length]), 'Mod+Alt+]');
      command('Previous tab', () => ws.open(visible[(index + visible.length - 1) % visible.length]), 'Mod+Alt+[');
    }
    if (temporary) command('Save to workspace', ws.keepExample, 'Mod+S');
    else {
      command('Save file', () => void ws.flush(), 'Mod+S');
      command('File details', () => show({ title: 'File details', node: file }));
      command('History', () => show({ title: 'History', node: file }));
      command('Rename file', () => show({ title: 'Rename', node: file }));
      command('Duplicate file', () => show({ title: 'Duplicate', node: file }));
      command('Move file', () => show({ title: 'Move to', node: file }));
      if (problem) {
        command('Edit problem', () => show({ title: 'Edit problem', problem }));
        command(problem.queued ? 'Unqueue' : problem.progress === 'Solved' ? 'Revisit' : 'Upsolve',
          () => save({ ...problem, queued: !problem.queued }));
      }
    }
  }

  const onShortcut = useEffectEvent((event: KeyboardEvent) => {
    if (event.isComposing || event.getModifierState('AltGraph')) return;
    if (document.querySelector('[role="dialog"]:not([data-workspace-drawer]), [role="menu"], [role="listbox"]')) return;
    if (event.target instanceof HTMLInputElement && !event.ctrlKey && !event.metaKey) return;
    const combo = [
      (event.metaKey || event.ctrlKey) && 'Mod', event.altKey && 'Alt', event.shiftKey && 'Shift',
      event.code === 'BracketLeft' ? '[' : event.code === 'BracketRight' ? ']' : event.code.replace(/^Key/, ''),
    ].filter(Boolean).join('+');
    // CodeMirror's Format on Save consumes Mod+S before the workspace sees it.
    const editorSave = combo === 'Mod+S' && event.target instanceof Element && event.target.closest('.cm-content');
    if (event.defaultPrevented && !editorSave) return;
    if (combo === 'F1' || combo === 'Mod+Shift+P') {
      event.preventDefault();
      show({ title: 'Command palette' });
      return;
    }
    const selected = commands.find(c => c.shortcut === combo);
    if (!selected) return;
    event.preventDefault();
    if (!event.repeat) selected.run();
  });
  useEffect(() => {
    const key = (event: KeyboardEvent) => onShortcut(event);
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, []);

  const names = new Set<string>();
  const repeated = new Set<string>();
  for (const id of visible) {
    const tab = ws.examples[id] ?? items[id];
    if (tab.kind !== 'file') continue;
    if (names.has(tab.name)) repeated.add(tab.name);
    names.add(tab.name);
  }

  return <div className={'grid min-w-0 gap-3 ' + (wide && sidebar ? 'grid-cols-[16rem_minmax(0,1fr)]' : 'grid-cols-1')}>
    <Explorer ws={ws} wide={wide} sidebar={sidebar} hide={hide} show={show} />
    <div className="min-w-0">
      <div className="@container rounded-t-xl border border-b-0 bg-muted/50 pr-1">
        <div className="grid min-w-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-1 @[40rem]:flex">
          <div className="flex min-w-0 items-center gap-1">
            <div ref={tabs} tabIndex={0} aria-label="Open files" className="flex min-w-0 overflow-x-auto rounded-tl-xl">
              {visible.map(id => {
                const tab = ws.examples[id] ?? items[id];
                if (tab.kind !== 'file') return null;
                const active = file?.id === id;
                const Icon = ws.examples[id] ? BookOpen : FileCode2;
                const path = [...ancestors(items, tab.parent).map(f => f.name), tab.name].join(' / ');
                const actions = <>
                  {!ws.examples[id] && <>
                    <DropdownMenuItem onSelect={() => show({ title: 'File details', node: tab })}><Info />File details</DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => show({ title: 'Rename', node: tab })}><Pencil />Rename</DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => show({ title: 'History', node: tab })}><History />History</DropdownMenuItem>
                  </>}
                  <DropdownMenuItem onSelect={() => ws.close(id)}><X />Close tab</DropdownMenuItem>
                </>;
                return <ContextActions key={id} actions={actions}><div className={'group flex shrink-0 items-center gap-1 border-t-2 border-r pr-1 ' +
                  (active ? 'border-t-blue-500 bg-card text-foreground' : 'border-t-transparent text-muted-foreground hover:bg-muted')}>
                  <button className="flex h-10 items-center gap-2 pl-3 font-mono text-xs sm:h-9" title={path}
                    aria-pressed={active} onClick={() => ws.open(id)}>
                    <Icon size={14} className="hidden sm:block" />
                    <span className="max-w-[26vw] truncate sm:max-w-44">{repeated.has(tab.name) ? path : tab.name}</span>
                  </button>
                  <button aria-label={'Close ' + tab.name} className="rounded p-2 text-muted-foreground hover:bg-muted hover:text-foreground sm:p-1.5" onClick={() => ws.close(id)}><X size={13} /></button>
                </div></ContextActions>;
              })}
            </div>
            <Hint label="New file" shortcut="Mod+Alt+N"><Button variant="ghost" size="icon-sm" aria-label="Create file"
              onClick={() => show({ title: 'New file', parent: ws.parent })}><Plus /></Button></Hint>
          </div>
          {temporary && <Button size="sm" variant="outline" className="ml-auto text-xs" onClick={ws.keepExample}>Save to workspace</Button>}
          {problem && file && <div className="order-last col-span-2 flex w-full min-w-0 items-center gap-1 px-2 pb-1 @[40rem]:order-none @[40rem]:ml-auto @[40rem]:w-auto @[40rem]:max-w-[52%] @[40rem]:shrink-0 @[40rem]:border-r @[40rem]:pb-0">
            <div className="flex min-w-0 flex-auto items-center @[40rem]:max-w-44">
              <button title={problem.notes || problem.title + ' · Edit problem'} className="truncate text-left text-xs font-medium hover:underline" onClick={() => show({ title: 'Edit problem', problem })}>{problem.title}</button>
              <a href={problem.url} target="_blank" rel="noopener noreferrer" className="shrink-0 p-2 text-muted-foreground hover:text-foreground" aria-label="Open problem"><ExternalLink size={14} /></a>
            </div>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="sm" className="text-xs">
                  <span className={'size-2 rounded-full ' + (problem.progress === 'Solved' ? 'bg-emerald-500' : problem.progress === 'Tried' ? 'bg-amber-500' : 'bg-muted-foreground')} />
                  {problem.progress}<ChevronDown className="size-3" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent>
                <DropdownMenuRadioGroup value={problem.progress}>
                  {(['To do', 'Tried', 'Solved'] as const).map(progress =>
                    <DropdownMenuRadioItem key={progress} value={progress} onSelect={() => {
                      if (progress === problem.progress) return;
                      save(mark(problem, progress, file));
                      if (progress === 'Solved') toast('Marked solved', {
                        description: 'Saved a snapshot of ' + file.name + ' and its tests.',
                        action: { label: 'View in History', onClick: () => show({ title: 'History', node: file }) },
                      });
                    }}>{progress}</DropdownMenuRadioItem>)}
                </DropdownMenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>
            <Button size="sm" className="text-xs aria-pressed:bg-blue-500/10 aria-pressed:text-blue-700 dark:aria-pressed:text-blue-300" variant="ghost"
              aria-pressed={problem.queued} onClick={() => save({ ...problem, queued: !problem.queued })}>
              <Bookmark fill={problem.queued ? 'currentColor' : 'none'} />{problem.progress === 'Solved' ? 'Revisit' : 'Upsolve'}
            </Button>
          </div>}
          {file && !temporary && <div className={'ml-auto flex shrink-0 items-center' + (problem ? ' @[40rem]:ml-0' : '')}>
            <Button variant="ghost" size="sm" className="text-xs" onClick={() => show({ title: 'File details', node: file })}>
              {problem ? 'Details' : <><Link2 />Link problem</>}
            </Button>
            <Hint label="History"><Button variant="ghost" size="icon-sm" aria-label="History" onClick={() => show({ title: 'History', node: file })}><History /></Button></Hint>
          </div>}
        </div>
      </div>
      {draft ? <DraftContext.Provider value={draft}>{children}</DraftContext.Provider> :
        <div className="grid min-h-72 place-content-center justify-items-center gap-3 rounded-b-xl border">
          <Button onClick={() => show({ title: 'New file', parent: ws.parent })}>Create a file</Button>
          <Button variant="outline" onClick={() => show({ title: 'Quick open' })}>Open a file</Button>
        </div>}
    </div>
    {action && <LibraryDialog key={action.title} commands={commands} ws={ws} action={action} dismiss={opened => { show(undefined); if (opened) hide(); }} />}
  </div>;
}
