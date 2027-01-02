import { useEffect, useRef, useState, type ReactNode } from 'react';
import { BookOpen, Bookmark, ChevronDown, ExternalLink, FileCode2, History, Link2, Plus, X } from 'lucide-react';
import { Hint } from '@/components/hint';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { DraftContext } from '@/lib/draft';
import { ancestors, mark } from '@/lib/workspace';
import { Explorer } from './explorer';
import { LibraryDialog, type Action } from './library-dialog';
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
  }, [file?.id, sidebar, wide]);
  const linked = file && items[file.problem];
  const problem = linked?.kind === 'problem' ? linked : undefined;
  const hide = () => { if (!wide) toggle(false); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (document.querySelector('[role="dialog"]:not([data-workspace-drawer])')) return;
      if (e.defaultPrevented || !(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== 'p') return;
      e.preventDefault();
      show({ title: 'Quick open' });
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, []);

  const temporary = file && ws.examples[file.id];
  const visible = ws.tabs.filter(id => ws.examples[id] || items[id]?.kind === 'file' && !items[id].trashed);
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
      <div className="flex min-w-0 items-center gap-1 rounded-t-xl border border-b-0 bg-muted/50 pr-1">
        <div ref={tabs} tabIndex={0} aria-label="Open files" className="flex min-w-0 overflow-x-auto rounded-tl-xl">
          {visible.map(id => {
            const tab = ws.examples[id] ?? items[id];
            if (tab.kind !== 'file') return null;
            const active = file?.id === id;
            const Icon = ws.examples[id] ? BookOpen : FileCode2;
            const path = [...ancestors(items, tab.parent).map(f => f.name), tab.name].join(' / ');
            return <div key={id} className={'group flex shrink-0 items-center gap-1 border-t-2 border-r pr-1 ' +
              (active ? 'border-t-blue-500 bg-card text-foreground' : 'border-t-transparent text-muted-foreground hover:bg-muted')}>
              <button className="flex h-10 items-center gap-2 pl-3 font-mono text-xs sm:h-9" title={path}
                aria-pressed={active} onClick={() => ws.open(id)}>
                <Icon size={14} className="hidden sm:block" />
                <span className="max-w-[26vw] truncate sm:max-w-44">{repeated.has(tab.name) ? path : tab.name}</span>
              </button>
              <button aria-label={'Close ' + tab.name} className="rounded p-2 text-muted-foreground hover:bg-muted hover:text-foreground sm:p-1.5" onClick={() => ws.close(id)}><X size={13} /></button>
            </div>;
          })}
        </div>
        <Hint label="New file"><Button variant="ghost" size="icon-sm" aria-label="Create file"
          onClick={() => show({ title: 'New file', parent: file?.parent })}><Plus /></Button></Hint>
        {temporary && <Button size="sm" variant="outline" className="ml-auto text-xs" onClick={ws.keepExample}>Save to workspace</Button>}
        {file && !temporary && <div className="ml-auto flex shrink-0 items-center">
          <Button variant="ghost" size="sm" className="text-xs" onClick={() => show({ title: 'File details', node: file })}>
            {problem ? 'Details' : <><Link2 />Link problem</>}
          </Button>
          <Hint label="History"><Button variant="ghost" size="icon-sm" aria-label="History" onClick={() => show({ title: 'History', node: file })}><History /></Button></Hint>
        </div>}
      </div>
      {problem && file && <div className="flex min-w-0 flex-wrap items-center gap-1 border-x border-t bg-card px-2 py-1">
        <div className="flex min-w-0 flex-1 items-center sm:flex-none sm:max-w-[45%]">
          <button title={problem.title + ' · Edit problem'} className="truncate text-left text-sm font-medium hover:underline" onClick={() => show({ title: 'Edit problem', problem })}>{problem.title}</button>
          <a href={problem.url} target="_blank" rel="noopener noreferrer" className="shrink-0 p-2 text-muted-foreground hover:text-foreground" aria-label="Open problem"><ExternalLink size={14} /></a>
        </div>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="secondary" size="sm" className="text-xs">
              <span className={'size-2 rounded-full ' + (problem.progress === 'Solved' ? 'bg-emerald-500' : problem.progress === 'Tried' ? 'bg-amber-500' : 'bg-muted-foreground')} />
              {problem.progress}<ChevronDown className="size-3" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>{(['To do', 'Tried', 'Solved'] as const).map(progress =>
            <DropdownMenuItem key={progress} onSelect={() => save(mark(problem, progress, file))}>{progress === 'Solved' ? 'Solved · save this revision' : progress}</DropdownMenuItem>)}</DropdownMenuContent>
        </DropdownMenu>
        <Button size="sm" className="text-xs aria-pressed:bg-blue-500/10 aria-pressed:text-blue-700 dark:aria-pressed:text-blue-300" variant="ghost"
          aria-pressed={problem.queued} onClick={() => save({ ...problem, queued: !problem.queued })}>
          <Bookmark fill={problem.queued ? 'currentColor' : 'none'} />{problem.progress === 'Solved' ? 'Revisit' : 'Upsolve'}
        </Button>
        {problem.notes && <button onClick={() => show({ title: 'Edit problem', problem })} title={problem.notes}
          className="hidden min-w-0 flex-1 truncate text-left text-xs text-muted-foreground hover:underline md:block">{problem.notes}</button>}
      </div>}
      {draft ? <DraftContext.Provider value={draft}>{children}</DraftContext.Provider> :
        <div className="grid min-h-72 place-content-center justify-items-center gap-3 rounded-b-xl border">
          <Button onClick={() => show({ title: 'New file' })}>Create a file</Button>
          <Button variant="outline" onClick={() => show({ title: 'Quick open' })}>Open a file</Button>
        </div>}
    </div>
    {action && <LibraryDialog ws={ws} action={action} dismiss={opened => { show(undefined); if (opened) hide(); }} />}
  </div>;
}
