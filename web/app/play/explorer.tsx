import { useRef, useState, type DragEvent } from 'react';
import { Bookmark, Check, ChevronDown, ChevronRight, FileCode2, FilePlus2, FolderClosed, FolderOpen, FolderPlus, MoreHorizontal, Pin, Plus, Search, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { ancestors, backup, blank, merge, place, readBackup, solution, type Entry, type Folder, type Problem, type Solution } from '@/lib/workspace';
import type { Workspace } from './use-library';
import type { Action } from './library-dialog';

type Node = Solution | Folder;
type Props = { ws: Workspace; show: (action: Action) => void; hide: () => void };
const row = 'flex w-full min-w-0 items-center gap-1.5 rounded-md px-1.5 py-1.5 text-left hover:bg-muted';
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

export function Explorer({ ws, show, hide }: Props) {
  const { items, file, save } = ws;
  const [mode, setMode] = useState<'Files' | 'Problems' | 'Trash'>('Files');
  const [query, setQuery] = useState('');
  const [closed, collapse] = useState<Set<string>>(new Set());
  const input = useRef<HTMLInputElement>(null);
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
  const results = problems.filter(p => matches(p, attempts.get(p.id) ?? [], query))
    .sort((a,b) => Math.max(b.updated, attempts.get(b.id)?.[0]?.updated ?? 0) - Math.max(a.updated, attempts.get(a.id)?.[0]?.updated ?? 0));
  const open = (id: string) => { ws.open(id); hide(); };
  const add = (parent = '') => show({ title: 'New file', parent });
  const descendants = (node: Node) => nodes.filter(e => ancestors(items, e.parent).some(a => a.id === node.id));

  function trash(node: Node) {
    const group = [node, ...descendants(node)];
    save(...group.map(e => ({ ...e, trashed: true })));
    group.forEach(e => ws.close(e.id));
    toast('Moved to Trash', { action: { label: 'Undo', onClick: () => save(...group) } });
  }

  function restore(node: Node) {
    const parent = items[node.parent]?.trashed ? '' : node.parent;
    const group = all.filter((e): e is Node => e.trashed && 'parent' in e && ancestors(items, e.parent).some(a => a.id === node.id));
    save(place(items, node, parent, node.name, true), ...group.map(e => ({ ...e, trashed: false })));
  }

  function drop(event: DragEvent, parent: string) {
    event.preventDefault();
    event.stopPropagation();
    const node = items[event.dataTransfer.getData('application/x-cpl-entry')];
    if (!node || !('parent' in node)) return;
    try { save(place(items, node, parent, node.name)); } catch (e) { toast.error((e as Error).message); }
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

  function tree(parent: string, depth = 0): React.ReactNode {
    return nodes.filter(n => n.parent === parent).map(n => {
      const folder = n.kind === 'folder';
      const expanded = !closed.has(n.id);
      const p = !folder && items[n.problem];
      return <div key={n.id}>
        <div className={'flex items-center rounded-md ' + (file?.id === n.id ? 'bg-accent font-medium text-accent-foreground' : '')}
          style={{ paddingLeft: Math.min(depth, 6) * 12 }} draggable
          onDragStart={e => e.dataTransfer.setData('application/x-cpl-entry', n.id)}
          onDragOver={e => e.preventDefault()} onDrop={e => drop(e, folder ? n.id : parent)}>
          <button className={row} title={n.name} aria-expanded={folder ? expanded : undefined} onClick={() => {
            if (!folder) return open(n.id);
            const next = new Set(closed);
            if (expanded) next.add(n.id); else next.delete(n.id);
            collapse(next);
          }}>
            {folder ? expanded ? <><ChevronDown size={12} /><FolderOpen size={15} /></> : <><ChevronRight size={12} /><FolderClosed size={15} /></>
              : p && p.kind === 'problem' && p.progress === 'Solved' ? <Check size={15} className="text-emerald-600" /> : <FileCode2 size={15} className="text-muted-foreground" />}
            <span className="truncate">{n.name}</span>
            {n.pinned && <Pin size={12} />}
            {!folder && n.template && <span className={muted}>Template</span>}
          </button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild><Button variant="ghost" size="icon-xs" aria-label={'Actions for ' + n.name}><MoreHorizontal /></Button></DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              {folder && <DropdownMenuItem onSelect={() => add(n.id)}>New file here</DropdownMenuItem>}
              {folder && <DropdownMenuItem onSelect={() => show({ title: 'New folder', parent: n.id })}>New subfolder</DropdownMenuItem>}
              {!folder && <DropdownMenuItem onSelect={() => show({ title: 'File details', node: n })}>File details</DropdownMenuItem>}
              <DropdownMenuItem onSelect={() => show({ title: 'Rename or move', node: n })}>Rename or move</DropdownMenuItem>
              <DropdownMenuItem onSelect={() => save({ ...n, pinned: !n.pinned })}>{n.pinned ? 'Unpin' : 'Pin'}</DropdownMenuItem>
              {!folder && <DropdownMenuItem onSelect={() => show({ title: 'Duplicate', node: n })}>Duplicate</DropdownMenuItem>}
              {!folder && <DropdownMenuItem onSelect={() => download(n.name, n.source)}>Download .cp</DropdownMenuItem>}
              {folder && <DropdownMenuItem onSelect={() => {
                const ids = new Set(descendants(n).flatMap(e => e.kind === 'file' ? [e.problem] : []));
                const todo = problems.filter(e => ids.has(e.id) && e.progress !== 'Solved');
                save(...todo.map(p => ({ ...p, queued: true })));
                toast.success(todo.length + ' problems queued for upsolve');
              }}>Queue unsolved problems</DropdownMenuItem>}
              <DropdownMenuItem variant="destructive" onSelect={() => trash(n)}>Move to Trash</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        {folder && expanded && tree(n.id, depth + 1)}
      </div>;
    });
  }

  return <aside aria-label="Workspace" className="flex max-h-[76dvh] min-h-72 min-w-0 flex-col gap-2 rounded-xl border bg-card p-2 text-[13px] lg:max-h-[max(28rem,calc(100dvh-12rem))]">
    <div className="flex items-center gap-1 border-b pb-2">
      {(['Files','Problems'] as const).map(v => <Button key={v} variant={mode === v ? 'secondary' : 'ghost'} size="sm" aria-pressed={mode === v} onClick={() => setMode(v)}>{v}</Button>)}
      <Button size="icon-sm" className="ml-auto" variant="ghost" title="Quick open (Ctrl/⌘ + P)" aria-label="Quick open" onClick={() => show({ title: 'Quick open' })}><Search /></Button>
    </div>
    {mode === 'Files' && <>
      <div className="flex items-center gap-1" onDragOver={e => e.preventDefault()} onDrop={e => drop(e, '')}>
        <span className="mr-auto pl-2 text-xs font-medium text-muted-foreground">Workspace</span>
        <Button size="icon-xs" variant="ghost" title="New file" aria-label="New file" onClick={() => add()}><FilePlus2 /></Button>
        <Button size="icon-xs" variant="ghost" title="New folder" aria-label="New folder" onClick={() => show({ title: 'New folder' })}><FolderPlus /></Button>
      </div>
      <div tabIndex={0} className="min-h-24 flex-1 overflow-auto" onDragOver={e => e.preventDefault()} onDrop={e => drop(e, '')}>
        {tree('')}
        {!nodes.length && <button className={row} onClick={() => add()}>Create a file</button>}
      </div>
    </>}
    {mode === 'Problems' && <>
      <input className="w-full rounded-md border bg-background p-2" aria-label="Filter problems" placeholder="Tag, judge, 1600-1900, month…" value={query} onChange={e => setQuery(e.target.value)} />
      <div className="flex flex-wrap gap-1">
        {['All', 'Upsolve', 'Revisit', 'Solved'].map(q => <Button key={q} size="xs" variant={(query || 'All') === q ? 'secondary' : 'ghost'} onClick={() => setQuery(q === 'All' ? '' : q)}>{q}</Button>)}
        {live.map(e => e.kind === 'view' && <div key={e.id} className="flex max-w-full items-center rounded-md border">
          <button className="truncate px-2 py-1" title={e.query} onClick={() => setQuery(e.query)}>{e.name}</button>
          <Button size="icon-xs" variant="ghost" aria-label={'Remove search ' + e.name} onClick={() => save({ ...e, trashed: true })}><Trash2 /></Button>
        </div>)}
        {query && <Button size="xs" variant="ghost" onClick={() => show({ title: 'Save search', query })}>Save search</Button>}
      </div>
      <div tabIndex={0} className="min-h-24 flex-1 overflow-auto">
        {results.map(p => {
          const list = attempts.get(p.id) ?? [];
          const start = () => show({ title: 'New file', problem: p });
          return <div key={p.id} className="border-b py-2">
            <button className={row + ' font-medium'} onClick={() => list.length ? open(list[0].id) : start()}>
              <span className="truncate">{p.title}</span>{p.queued && <Bookmark size={14} fill="currentColor" />}
            </button>
            <button className={row + ' ' + muted} onClick={() => show({ title: 'Edit problem', problem: p })}>
              {[p.progress, p.rating, p.tags].filter(Boolean).join(' · ')}
            </button>
            {list.map(f => <button className={row} key={f.id} onClick={() => open(f.id)}><FileCode2 size={13} /><span className="truncate">{f.name}</span></button>)}
            <Button variant="ghost" size="xs" onClick={start}><Plus />Attempt</Button>
            <Button variant="ghost" size="xs" onClick={() => save({ ...p, queued: !p.queued })}>{p.queued ? 'Unqueue' : p.progress === 'Solved' ? 'Revisit' : 'Upsolve'}</Button>
          </div>;
        })}
        {!results.length && <p className="p-2 text-muted-foreground">{query ? 'No matching problems.' : 'Save a problem URL or link a file to start tracking progress.'}</p>}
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
    <div className="flex items-center gap-1 border-t pt-2">
      <Button variant="ghost" size="xs" onClick={() => show({ title: 'New contest' })}><Plus />Contest</Button>
      <Button variant="ghost" size="icon-xs" title="Trash" aria-label="Trash" onClick={() => setMode('Trash')}><Trash2 /></Button>
      <input hidden ref={input} multiple type="file" accept=".cp,.json" onChange={e => { void upload(Array.from(e.target.files ?? [])); e.target.value = ''; }} />
      <DropdownMenu>
        <DropdownMenuTrigger asChild><Button className="ml-auto" variant="ghost" size="icon-xs" aria-label="Workspace actions"><MoreHorizontal /></Button></DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuItem onSelect={() => input.current?.click()}>Import .cp or backup</DropdownMenuItem>
          <DropdownMenuItem onSelect={() => download('cp-workspace.json', backup(items))}>Export workspace</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  </aside>;
}
