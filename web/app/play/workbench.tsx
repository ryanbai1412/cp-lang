import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Bookmark, ExternalLink, History, Link2, Plus, X } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { DraftContext } from '@/lib/draft';
import { mark } from '@/lib/workspace';
import { Explorer } from './explorer';
import { LibraryDialog, type Action } from './library-dialog';
import type { Workspace } from './use-library';

export function Workbench({ ws, sidebar, toggle, children }: {
  ws: Workspace; sidebar: boolean; toggle: (value: boolean) => void; children: ReactNode;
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
  }, [file?.id]);
  const linked = file && items[file.problem];
  const problem = linked?.kind === 'problem' ? linked : undefined;
  const hide = () => { if (matchMedia('(max-width: 1023px)').matches) toggle(false); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.defaultPrevented || !(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== 'p') return;
      e.preventDefault();
      show({ title: 'Quick open' });
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, []);

  return <div className={'grid min-w-0 gap-3 ' + (sidebar ? 'lg:grid-cols-[15rem_minmax(0,1fr)]' : 'grid-cols-1')}>
    <div hidden={!sidebar} className="min-w-0"><Explorer ws={ws} hide={hide} show={show} /></div>
    <div className="min-w-0">
      <div className="mb-2 flex min-w-0 items-center gap-1">
        <div ref={tabs} tabIndex={0} className="flex min-w-0 items-center gap-1 overflow-x-auto">
          {ws.tabs.map(id => {
            const tab = items[id];
            if (tab?.kind !== 'file' || tab.trashed) return null;
            return <div key={id} className={'flex shrink-0 items-center gap-1 rounded-md px-2 py-1 ' +
              (file?.id === id ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground hover:bg-muted')}>
              <button className="max-w-40 truncate font-mono text-xs" aria-pressed={file?.id === id} onClick={() => ws.open(id)}>{tab.name}</button>
              <button aria-label={'Close ' + tab.name} className="rounded p-1 hover:bg-background" onClick={() => ws.close(id)}><X size={12} /></button>
            </div>;
          })}
        </div>
        <Button variant="ghost" size="icon-xs" aria-label="Create file" title="New file" onClick={() => show({ title: 'New file', parent: file?.parent })}><Plus /></Button>
        {file && <div className="ml-auto flex shrink-0 items-center gap-1">
          <Button variant="ghost" size="xs" onClick={() => show({ title: 'File details', node: file })}>
            {problem ? 'Details' : <><Link2 />Link problem</>}
          </Button>
          <Button variant="ghost" size="icon-xs" title="History" aria-label="History" onClick={() => show({ title: 'History', node: file })}><History /></Button>
        </div>}
      </div>
      {problem && file && <div className="mb-2 flex flex-wrap items-center gap-1">
        <button className="max-w-64 truncate px-1 text-sm font-medium hover:underline" onClick={() => show({ title: 'Edit problem', problem })}>{problem.title}</button>
        <a href={problem.url} target="_blank" rel="noopener noreferrer" className="mr-2 p-1" aria-label="Open problem"><ExternalLink size={14} /></a>
        <DropdownMenu>
          <DropdownMenuTrigger asChild><Button variant="outline" size="xs">{problem.progress}</Button></DropdownMenuTrigger>
          <DropdownMenuContent>{(['To do', 'Tried', 'Solved'] as const).map(progress =>
            <DropdownMenuItem key={progress} onSelect={() => save(mark(problem, progress, file))}>{progress === 'Solved' ? 'Solved · save this revision' : progress}</DropdownMenuItem>)}</DropdownMenuContent>
        </DropdownMenu>
        <Button size="xs" variant={problem.queued ? 'secondary' : 'ghost'} aria-pressed={problem.queued} onClick={() => save({ ...problem, queued: !problem.queued })}>
          <Bookmark fill={problem.queued ? 'currentColor' : 'none'} />{problem.progress === 'Solved' ? 'Revisit' : 'Upsolve'}
        </Button>
        <span className="truncate text-xs text-muted-foreground">{problem.notes}</span>
      </div>}
      {draft ? <DraftContext.Provider value={draft}>{children}</DraftContext.Provider> :
        <div className="grid min-h-72 place-content-center justify-items-center gap-3 rounded-xl border">
          <Button onClick={() => show({ title: 'New file' })}>Create a file</Button>
          <Button variant="outline" onClick={() => show({ title: 'Quick open' })}>Open a file</Button>
        </div>}
    </div>
    {action && <LibraryDialog ws={ws} action={action} dismiss={opened => { show(undefined); if (opened) hide(); }} />}
  </div>;
}
