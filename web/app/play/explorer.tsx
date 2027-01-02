import { rowLayout, useSelection } from './selection';
import { EditorInput } from '@/components/ui/editor-input';
import { useRef, useState, type DragEvent } from 'react';
import { Dialog } from 'radix-ui';
import { Bookmark, BookmarkMinus, Keyboard, ListChecks, Square, SquareCheck, Check, Circle, Copy, ExternalLink, Info, Pencil, PinOff, Download, FolderInput, Upload, Trophy, X, ChevronDown, ChevronRight, FileCode2, FilePlus2, FolderClosed, FolderOpen, FolderPlus, MoreHorizontal, Pin, Plus, Search, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { Hint } from '@/components/hint';
import { Button } from '@/components/ui/button';
import { ContextActions, DropdownMenuShortcut, DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { ancestors, backup, blank, merge, place, readBackup, solution, type Entry, type Folder, type Problem, type Solution } from '@/lib/workspace';
import type { Workspace } from './use-library';
import type { Action } from './library-dialog';

type Node = Solution | Folder;
type Props = { ws: Workspace; wide: boolean; sidebar: boolean; show: (action: Action) => void; hide: () => void };
const row = rowLayout + ' hover:bg-muted';
const muted = 'text-xs text-muted-foreground';

function download(name: string, data: string) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([data], { type: 'application/octet-stream' }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}

function matches(p: Problem, attempts: Solution[], query: string) {
  const text = [p.title, p.url, p.progress, p.tags, p.notes, ...attempts.flatMap(f => [f.name, f.tags, f.notes])].join(' ').toLowerCase();
  return query.trim().toLowerCase().split(/\s+/).every(word => {
    const range = /^(\d+)-(\d+)$/.exec(word);
    if (range) return p.rating !== undefined && p.rating >= Number(range[1]) && p.rating <= Number(range[2]);
    if (word === 'month') return Date.now() - Math.max(p.updated, ...attempts.map(a => a.updated)) < 30 * 86400000;
    if (word === 'solved' || word === 'tried') return p.progress.toLowerCase() === word;
    if (word === 'unsolved') return p.progress !== 'Solved';
    if (word === 'upsolve' || word === 'revisit') return p.queued && (word === 'revisit') === (p.progress === 'Solved');
    return text.includes(word);
  });
}

export function Explorer({ ws, wide, sidebar, show, hide }: Props) {
  const { items, file, save } = ws;
  const selection = useSelection();
  const [mode, changeMode] = useState<'Files' | 'Problems' | 'Trash'>('Files');
  const [query, filter] = useState('');
  const { closed, collapse, reveal } = ws;
  const [dragging, setDragging] = useState('');
  const [destination, setDestination] = useState<string>();
  const input = useRef<HTMLInputElement>(null);
  function setMode(value: typeof mode) {
    selection.clear();
    changeMode(value);
  }
  function setQuery(value: string) {
    selection.clear();
    filter(value);
  }
  if (!sidebar) return null;
  const all = Object.values(items);
  const live = all.filter(e => !e.trashed);
  const nodes = live.filter((e): e is Node => 'parent' in e)
    .sort((a,b) => Number(b.pinned) - Number(a.pinned) || b.kind.localeCompare(a.kind) || a.name.localeCompare(b.name, undefined, { numeric: true }));
  const problems = live.filter((e): e is Problem => e.kind === 'problem');
  const files = nodes.filter((e): e is Solution => e.kind === 'file');
  const attempts = new Map<string, Solution[]>();
  for (const f of files.sort((a,b) => b.updated - a.updated)) {
    const list = attempts.get(f.problem) ?? [];
    list.push(f);
    attempts.set(f.problem, list);
  }
  const results = mode !== 'Problems' ? [] : problems.filter(p => matches(p, attempts.get(p.id) ?? [], query))
    .sort((a,b) => Math.max(b.updated, attempts.get(b.id)?.[0]?.updated ?? 0) - Math.max(a.updated, attempts.get(a.id)?.[0]?.updated ?? 0));
  const open = (id: string) => { ws.open(id); hide(); };
  const add = (parent = ws.parent) => show({ title: 'New file', parent });
  const descendants = (node: Node) => nodes.filter(e => ancestors(items, e.parent).some(a => a.id === node.id));

  function trash(group: Node[]) {
    selection.clear();
    ws.trash(group);
  }

  function restore(node: Node) {
    const parent = items[node.parent]?.trashed ? '' : node.parent;
    const group = all.filter((e): e is Node => e.trashed && 'parent' in e && ancestors(items, e.parent).some(a => a.id === node.id));
    const restored = place(items, node, parent, node.name, true);
    save(restored, ...group.map(e => ({ ...e, trashed: false })));
    toast.success('Restored ' + restored.name);
  }

  function createActions(parent: string) {
    return <>
      <DropdownMenuItem onSelect={() => add(parent)}><FilePlus2 />New file</DropdownMenuItem>
      <DropdownMenuItem onSelect={() => show({ title: 'New folder', parent })}><FolderPlus />New folder</DropdownMenuItem>
    </>;
  }

  const source = items[dragging];
  const blocked = new Set<string>();
  if (source && 'parent' in source) {
    blocked.add(source.parent);
    for (const node of nodes) {
      if (node.name.toLowerCase() === source.name.toLowerCase()) blocked.add(node.parent);
    }
  }
  function dropTarget(parent: string) {
    function hover(event: DragEvent) {
      event.stopPropagation();
      if (!source || blocked.has(parent) ||
          ancestors(items, parent).some(dir => dir.id === dragging)) {
        setDestination(undefined);
        return;
      }
      event.preventDefault();
      event.dataTransfer.dropEffect = 'move';
      setDestination(parent);
    }
    return {
      onDragEnter: hover,
      onDragOver: hover,
      onDragLeave(event: DragEvent) {
        event.stopPropagation();
        const next = event.relatedTarget;
        if (next instanceof Element && next.closest('[data-drop-parent]')?.getAttribute('data-drop-parent') === parent) return;
        setDestination(current => current === parent ? undefined : current);
      },
      'data-drop-parent': parent,
      onDrop(event: DragEvent) {
        event.preventDefault();
        event.stopPropagation();
        if (!dragging) return;
        try {
          ws.move(dragging, parent);
          reveal(parent);
        } catch (e) { toast.error((e as Error).message); }
        setDragging('');
        setDestination(undefined);
      },
    };
  }

  async function upload(list: File[]) {
    try {
      const next = { ...items };
      const changes: Entry[] = [];
      for (const f of list) {
        const text = await f.text();
        if (f.name.endsWith('.json')) {
          const imported = merge(readBackup(text), next, {}).items;
          for (const e of Object.values(imported)) if (!next[e.id]) {
            next[e.id] = e;
            changes.push(e);
          }
        } else {
          const e = place(next, solution(f.name, '', { ...blank(), source: text }), '', f.name, true);
          next[e.id] = e;
          changes.push(e);
        }
      }
      save(...changes);
      const first = changes.find(e => e.kind === 'file' && !e.trashed);
      if (first) open(first.id);
      toast.success('Imported ' + changes.length + ' entries');
    } catch { toast.error('Could not read these files. Choose .cp files or a workspace backup.'); }
  }

  const progress = new Map<string, Set<string>>();
  for (const f of files) {
    if (!f.problem) continue;
    for (const dir of ancestors(items, f.parent)) {
      const ids = progress.get(dir.id) ?? new Set<string>();
      ids.add(f.problem);
      progress.set(dir.id, ids);
    }
  }

  const selected = selection.ids;
  const group = selected && mode === 'Files' ? nodes.filter(n =>
    selected.has(n.id) || ancestors(items, n.parent).some(dir => selected.has(dir.id))) : [];
  const linkedIds = new Set(group.flatMap(n => n.kind === 'file' ? [n.problem] : []));
  const targets = mode === 'Problems' ? results.filter(p => selected?.has(p.id)) : problems.filter(p => linkedIds.has(p.id));

  function queue(queued: boolean) {
    const changed = targets.filter(p => p.queued !== queued);
    save(...changed.map(p => ({ ...p, queued })));
    selection.clear();
    toast(changed.length + (changed.length === 1 ? ' problem' : ' problems') + (queued ? ' queued' : ' unqueued'));
  }

  const bulk = selected && <>
    <DropdownMenuItem onSelect={selection.selectAll}><ListChecks />Select all</DropdownMenuItem>
    <DropdownMenuItem disabled={!targets.some(p => !p.queued)} onSelect={() => queue(true)}><Bookmark />Queue</DropdownMenuItem>
    <DropdownMenuItem disabled={!targets.some(p => p.queued)} onSelect={() => queue(false)}><BookmarkMinus />Unqueue</DropdownMenuItem>
    {mode === 'Files' && <DropdownMenuItem variant="destructive" disabled={!group.length} onSelect={() => trash(group)}>
      <Trash2 />Move to Trash
    </DropdownMenuItem>}
  </>;

  function indicator(id: string) {
    return selected?.has(id) ? <SquareCheck size={16} className="shrink-0 text-blue-500" /> : <Square size={16} className="shrink-0" />;
  }

  function tree(parent: string, depth = 0): React.ReactNode {
    return nodes.filter(n => n.parent === parent).map(n => {
      const folder = n.kind === 'folder';
      const expanded = !closed.has(n.id);
      const linked = !folder && items[n.problem];
      const p = linked && linked.kind === 'problem' ? linked : undefined;
      const members = progress.get(n.id);
      const solved = members && [...members].filter(id => {
        const item = items[id];
        return item?.kind === 'problem' && item.progress === 'Solved';
      }).length;
      const actions = selected?.has(n.id) ? bulk : <>
        {createActions(folder ? n.id : parent)}
        <DropdownMenuSeparator />
        {folder && <DropdownMenuItem onSelect={() => show({ title: 'Folder details', node: n })}><Info />Folder details</DropdownMenuItem>}
        {folder && n.url && <DropdownMenuItem asChild>
          <a href={n.url} target="_blank" rel="noopener noreferrer"><ExternalLink />Open folder link</a>
        </DropdownMenuItem>}
        {!folder && <DropdownMenuItem onSelect={() => show({ title: 'File details', node: n })}><Info />File details</DropdownMenuItem>}
        <DropdownMenuItem onSelect={() => show({ title: 'Rename', node: n })}><Pencil />Rename<DropdownMenuShortcut aria-hidden>F2</DropdownMenuShortcut></DropdownMenuItem>
        <DropdownMenuItem onSelect={() => show({ title: 'Move to', node: n })}><FolderInput />Move to…</DropdownMenuItem>
        <DropdownMenuItem onSelect={() => save({ ...n, pinned: !n.pinned })}>{n.pinned ? <><PinOff />Unpin</> : <><Pin />Pin</>}</DropdownMenuItem>
        {!folder && <DropdownMenuItem onSelect={() => show({ title: 'Duplicate', node: n })}><Copy />Duplicate</DropdownMenuItem>}
        {!folder && <DropdownMenuItem onSelect={() => download(n.name, n.source)}><Download />Download .cp</DropdownMenuItem>}
        {folder && <DropdownMenuItem onSelect={() => {
          const ids = new Set(descendants(n).flatMap(e => e.kind === 'file' ? [e.problem] : []));
          const todo = problems.filter(e => ids.has(e.id) && e.progress !== 'Solved');
          save(...todo.map(p => ({ ...p, queued: true })));
          toast.success(todo.length + ' problems queued for upsolve');
        }}><Bookmark />Queue unsolved problems</DropdownMenuItem>}
        <DropdownMenuSeparator />
        <DropdownMenuItem variant="destructive" onSelect={() => trash([n, ...descendants(n)])}><Trash2 />Move to Trash</DropdownMenuItem>
      </>;
      return <div key={n.id} data-drop-folder={folder && destination === n.id || undefined}
        className="rounded-md data-drop-folder:outline-2 data-drop-folder:-outline-offset-2 data-drop-folder:outline-blue-500">
        <ContextActions actions={actions}>
          <div className={'flex items-center rounded-md ' + ((selected ? selected.has(n.id) : ws.treeId === n.id) ? 'bg-blue-500/10 font-medium text-blue-700 dark:text-blue-300' : 'hover:bg-muted focus-within:bg-muted')}
            style={{ paddingLeft: Math.min(depth, 6) * 12 }} draggable={!selected}
            onDragStart={e => {
              e.dataTransfer.effectAllowed = 'move';
              e.dataTransfer.setData('application/x-cpl-entry', n.id);
              setDragging(n.id);
            }}
            onDragEnd={() => { setDragging(''); setDestination(undefined); }}
            {...dropTarget(folder ? n.id : parent)}>
            <button data-entry={n.id} data-parent={parent} onFocus={() => ws.selectTree(n.id)} aria-pressed={selected?.has(n.id)} className={rowLayout} aria-current={file?.id === n.id} title={p ? n.name + ' · ' + p.title + ' · ' + p.progress : n.name} aria-expanded={folder ? expanded : undefined} onClick={event => {
              ws.selectTree(n.id);
              if (selection.choose(event, n.id)) return;
              if (!folder) return open(n.id);
              const next = new Set(closed);
              if (expanded) next.add(n.id); else next.delete(n.id);
              collapse(next);
            }}>
              {selected ? indicator(n.id) : folder ? expanded ? <><ChevronDown size={12} /><FolderOpen size={15} /></> : <><ChevronRight size={12} /><FolderClosed size={15} /></>
                : p?.progress === 'Solved' ? <Check size={15} className="shrink-0 text-emerald-600 dark:text-emerald-400" />
                : <FileCode2 size={15} className="shrink-0 text-muted-foreground" />}
              <span className="truncate">{n.name}</span>
              {members && <span aria-hidden className="ml-auto text-xs tabular-nums text-muted-foreground">{solved}/{members.size}</span>}
              {p?.queued && <Bookmark size={13} fill="currentColor" className="ml-auto shrink-0 text-blue-600 dark:text-blue-400" />}
              {p?.progress === 'Tried' && !p.queued && <Circle size={7} fill="currentColor" className="ml-auto shrink-0 text-amber-500" />}
              {n.pinned && <Pin size={12} />}
              {!folder && n.template && <span className={muted}>Template</span>}
            </button>
            <DropdownMenu>
              <DropdownMenuTrigger asChild><Button variant="ghost" size="icon-sm" className="text-muted-foreground hover:bg-transparent" aria-label={'Actions for ' + n.name}><MoreHorizontal /></Button></DropdownMenuTrigger>
              <DropdownMenuContent align="start">
                {actions}
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </ContextActions>
        {folder && expanded && tree(n.id, depth + 1)}
      </div>;
    });
  }

  const explorer = <aside onKeyDown={event => {
    if (event.target instanceof HTMLInputElement || event.defaultPrevented || event.nativeEvent.isComposing) return;
    if (!event.currentTarget.contains(event.target as HTMLElement)) return;
    if (event.target instanceof HTMLButtonElement && event.target.dataset.entry && !event.altKey) {
      const entry = items[event.target.dataset.entry];
      if (!event.ctrlKey && !event.metaKey && event.key === 'F2') {
        event.preventDefault();
        if (entry.kind === 'problem') show({ title: 'Edit problem', problem: entry });
        else if ('parent' in entry) show({ title: 'Rename', node: entry });
      } else if (!event.ctrlKey && !event.metaKey && !event.shiftKey &&
        (event.key === 'Delete' || event.key === 'Backspace') && 'parent' in entry) {
        event.preventDefault();
        if (!event.repeat && (!selected || selected.has(entry.id))) {
          trash(selected ? group : [entry, ...descendants(entry)]);
        }
      } else selection.navigate(event, event.target);
    }
    if (selected && event.key === 'Escape') {
      event.preventDefault();
      selection.clear();
    }
    if (selection.list.current?.contains(event.target as HTMLElement) && (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'a') {
      event.preventDefault();
      selection.selectAll();
    }
  }} aria-label="Workspace" className="flex h-full min-h-0 min-w-0 flex-col gap-2 bg-sidebar p-2 text-[13px] lg:absolute lg:inset-0 lg:rounded-xl lg:border">
    <div className="flex items-center gap-1">
      <div className="flex flex-1 rounded-lg bg-muted p-0.5">
        {(['Files','Problems'] as const).map(v =>
          <Button key={v} variant="segment" size="sm" aria-pressed={mode === v} onClick={() => setMode(v)}
            className="flex-1 px-2 text-[13px]">{v}</Button>)}
      </div>
      <Hint label="Quick open" shortcut="Mod+P">
        <Button size="icon-sm" variant="ghost" aria-label="Quick open" onClick={() => show({ title: 'Quick open' })}><Search /></Button>
      </Hint>
      <input hidden ref={input} multiple type="file" accept=".cp,.json" onChange={e => { void upload(Array.from(e.target.files ?? [])); e.target.value = ''; }} />
      <DropdownMenu>
        <Hint label="Workspace actions">
          <DropdownMenuTrigger asChild><Button variant="ghost" size="icon-sm" aria-label="Workspace actions"><MoreHorizontal /></Button></DropdownMenuTrigger>
        </Hint>
        <DropdownMenuContent align="end">
          <DropdownMenuItem onSelect={() => show({ title: 'Command palette' })}><Keyboard />Command palette<DropdownMenuShortcut aria-hidden>F1</DropdownMenuShortcut></DropdownMenuItem>
          {mode !== 'Trash' && <DropdownMenuItem onSelect={selection.start}><ListChecks />Select items</DropdownMenuItem>}
          <DropdownMenuItem onSelect={() => input.current?.click()}><Upload />Import .cp or backup</DropdownMenuItem>
          <DropdownMenuItem onSelect={() => download('cp-workspace.json', backup(items))}><Download />Export workspace</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => setMode('Trash')}><Trash2 />Trash</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {!wide && <Dialog.Close asChild><Button variant="ghost" size="icon-sm" aria-label="Close workspace"><X /></Button></Dialog.Close>}
    </div>
    {selected && <div className="flex items-center gap-1 border-b pb-1">
      <span aria-live="polite" className="mr-auto text-xs">{selected.size} selected</span>
      <DropdownMenu>
        <DropdownMenuTrigger asChild><Button size="sm" variant="outline">Actions</Button></DropdownMenuTrigger>
        <DropdownMenuContent>{bulk}</DropdownMenuContent>
      </DropdownMenu>
      <Button size="icon-sm" variant="ghost" aria-label="Clear selection" onClick={selection.clear}><X /></Button>
    </div>}
    {mode === 'Files' && <>
      {!selected && <div className="relative flex items-center gap-1 border-b pb-2">
        <Button variant="outline" size="sm" className="flex-1 text-xs" onClick={() => add()}><FilePlus2 />New file</Button>
        <Button variant="outline" size="sm" className="flex-1 text-xs" onClick={() => show({ title: 'New contest' })}><Trophy />Contest</Button>
        <Hint label="New folder"><Button size="icon-sm" variant="ghost" aria-label="New folder" onClick={() => show({ title: 'New folder', parent: ws.parent })}><FolderPlus /></Button></Hint>
        {dragging && <div data-target={destination === ''} {...dropTarget('')} className="absolute inset-0 bottom-2 grid place-items-center rounded-md border border-dashed bg-sidebar text-center text-xs data-[target=true]:border-blue-500 data-[target=true]:text-blue-600">Move to workspace root</div>}
      </div>}
      <div ref={selection.list} tabIndex={0} className="flex min-h-24 flex-1 flex-col overflow-auto [&>*]:shrink-0" {...dropTarget('')}>
        {tree('')}
        <ContextActions actions={createActions('')}>
          <div className="min-h-8 flex-1" data-workspace-root="" onClick={() => {
            selection.clear();
            ws.selectTree('');
          }} />
        </ContextActions>
        {!nodes.length && <button className={row} onClick={() => add()}>Create a file</button>}
      </div>
    </>}
    {mode === 'Problems' && <>
      <div className="relative">
        <EditorInput type="search" className="w-full rounded-md border bg-background p-2 text-base lg:text-sm" aria-label="Filter problems"
          placeholder="Title, tag or rating range" value={query} onChange={e => setQuery(e.target.value)} />
      </div>
      <div tabIndex={0} className="flex max-h-32 shrink-0 flex-wrap items-center gap-1 overflow-auto p-1">
        {['All', 'Upsolve', 'Revisit', 'Solved'].map(q => <Button key={q} size="xs" aria-pressed={(query || 'All') === q} className="px-1.5 max-lg:h-9 aria-pressed:bg-blue-500/10 aria-pressed:text-blue-700 dark:aria-pressed:text-blue-300" variant="ghost" onClick={() => setQuery(q === 'All' ? '' : q)}>{q}</Button>)}
        {live.map(e => e.kind === 'view' && <div key={e.id} className="flex max-w-full items-center rounded-md border">
          <button className="truncate px-2 py-1" title={e.query} onClick={() => setQuery(e.query)}>{e.name}</button>
          <Button size="icon-xs" variant="ghost" aria-label={'Remove search ' + e.name} onClick={() => save({ ...e, trashed: true })}><Trash2 /></Button>
        </div>)}
        {query && <Button size="xs" variant="ghost" onClick={() => show({ title: 'Save search', query })}>Save search</Button>}
      </div>
      <div ref={selection.list} tabIndex={0} className="flex min-h-24 flex-1 flex-col overflow-auto [&>*]:shrink-0">
        <div className="flex items-center justify-between border-b px-2 py-1 text-xs text-muted-foreground">
          <span>{results.length} {results.length === 1 ? 'problem' : 'problems'}</span>
          {query && <button className="py-1 hover:underline" onClick={() => setQuery('')}>Clear filter</button>}
        </div>
        {results.map(p => {
          const list = attempts.get(p.id) ?? [];
          const start = () => show({ title: 'New file', parent: list[0]?.parent ?? ws.parent, problem: p });
          const toggleQueue = () => save({ ...p, queued: !p.queued });
          const bookmark = p.queued ? 'Unqueue' : p.progress === 'Solved' ? 'Revisit' : 'Upsolve';
          const actions = selected?.has(p.id) ? bulk : <>
            <DropdownMenuItem onSelect={() => show({ title: 'Edit problem', problem: p })}><Pencil />Edit problem</DropdownMenuItem>
            <DropdownMenuItem asChild><a href={p.url} target="_blank" rel="noopener noreferrer"><ExternalLink />Open problem</a></DropdownMenuItem>
            <DropdownMenuItem onSelect={start}><Plus />New attempt</DropdownMenuItem>
            <DropdownMenuItem onSelect={toggleQueue}><Bookmark />{bookmark}</DropdownMenuItem>
          </>;
          return <ContextActions key={p.id} actions={actions}>
            <div className="border-b py-1 last:border-0">
              <div className="flex items-center">
                <button className={row + ' font-medium aria-pressed:bg-blue-500/10'} data-entry={p.id}
                  aria-pressed={selected?.has(p.id)} onClick={event => {
                    if (selection.choose(event, p.id)) return;
                    if (list.length) open(list[0].id); else start();
                  }}>
                  {selected && indicator(p.id)}
                  <span className="truncate">{p.title}</span>
                </button>
                <Hint label="New attempt"><Button variant="ghost" size="icon-sm" aria-label="Attempt" onClick={start}><Plus /></Button></Hint>
                <Hint label={bookmark}><Button variant="ghost" size="icon-sm" aria-label={bookmark} aria-pressed={p.queued} onClick={toggleQueue}>
                  <Bookmark fill={p.queued ? 'currentColor' : 'none'} />
                </Button></Hint>
                <DropdownMenu>
                  <DropdownMenuTrigger asChild><Button variant="ghost" size="icon-sm" aria-label={'Actions for ' + p.title}><MoreHorizontal /></Button></DropdownMenuTrigger>
                  <DropdownMenuContent>{actions}</DropdownMenuContent>
                </DropdownMenu>
              </div>
              <p className="truncate px-2 pb-1 text-xs text-muted-foreground">{[p.progress, p.rating, p.tags].filter(Boolean).join(' · ')}</p>
              {!selected && list.map(f => <button aria-current={file?.id === f.id} className={row + ' aria-current:bg-muted'} key={f.id} onClick={() => open(f.id)}><FileCode2 size={13} /><span className="truncate">{f.name}</span></button>)}
            </div>
          </ContextActions>;
        })}
        {!results.length && <p className="p-2 text-muted-foreground">{query ? 'No matches. Try a tag, “tried month” for the last 30 days, or “unsolved 1600-1900”.' : 'Save a problem URL or link a file to start tracking progress.'}</p>}
      </div>
      <Button variant="outline" size="sm" onClick={() => show({ title: 'Save problem' })}><Plus />Save problem</Button>
    </>}
    {mode === 'Trash' && <div tabIndex={0} className="flex-1 overflow-auto">
      <h2 className="p-2 font-semibold">Trash</h2>
      {all.filter((e): e is Node => e.trashed && 'parent' in e && !items[e.parent]?.trashed).map(n =>
        <div key={n.id} className="flex items-center justify-between gap-1 p-2"><span className="truncate">{n.name}</span>
          <Button size="xs" variant="outline" onClick={() => restore(n)}>Restore</Button></div>)}
      {!all.some(e => e.trashed && 'parent' in e) && <p className="p-2 text-muted-foreground">Trash is empty.</p>}
    </div>}
  </aside>;
  if (wide) return <div className="relative min-h-80">{explorer}</div>;
  return <Dialog.Root open={sidebar} onOpenChange={value => { if (!value) hide(); }}>
    <Dialog.Portal>
      <Dialog.Overlay className="fixed inset-0 z-40 bg-black/40" />
      <Dialog.Content data-workspace-drawer="" aria-describedby={undefined} className="fixed inset-y-0 left-0 z-40 w-[min(22rem,94vw)] shadow-xl">
        <Dialog.Title className="sr-only">Workspace</Dialog.Title>
        {explorer}
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
