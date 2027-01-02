import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { LibraryStore, cloud } from '@/lib/library-store';
import { importDraft, type Seed } from '@/lib/migrate-draft';
import { ancestors, checkpoint, merge, place, revisions, solution, stamp, type Entry, type Folder, type Library, type Snapshot, type Solution } from '@/lib/workspace';
import type { FileDraft } from '@/lib/draft';

const lastKey = (account: string) => 'cp-play-last:' + account;
function remember(account: string, id: string) {
  try { localStorage.setItem(lastKey(account), id); } catch { /* Optional preference */ }
}

export function useLibrary(seed: Seed | null) {
  const [items, render] = useState<Library>({});
  const data = useRef<Library>({});
  const [selected, select] = useState('');
  const [tabs, setTabs] = useState<string[]>([]);
  const [ready, setReady] = useState(false);
  const [status, setStatus] = useState('Opening…');
  const [error, setError] = useState('');
  const sessions = useRef(new Map<string, FileDraft['session']>());
  const storage = useRef<LibraryStore | null>(null);
  const pending = useRef(new Map<string, Entry>());
  const writing = useRef(false);
  const syncing = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const store = storage.current;
  const account = store?.meta.account ?? '';
  // Example tabs stay outside the library so backup, sync and account switches
  // only see files the user has explicitly kept.
  const [examples, setExamples] = useState<Record<string, Solution>>({});
  const active = examples[selected] ?? items[selected];
  const file = active?.kind === 'file' && !active.trashed ? active : undefined;

  const [treeSelection, selectTree] = useState<string>();
  const [closed, collapse] = useState<Set<string>>(new Set());
  const target = items[treeSelection ?? ''];
  const treeId = treeSelection === '' ? '' : target && !target.trashed ? target.id : file?.id;
  const treeNode = treeId ? items[treeId] : undefined;
  const parent = treeNode?.kind === 'folder' ? treeNode.id : treeNode?.kind === 'file' ? treeNode.parent : '';

  function reveal(parent: string) {
    const path = ancestors(items, parent);
    collapse(prev => {
      const next = new Set(prev);
      for (const dir of path) next.delete(dir.id);
      return next;
    });
  }

  function open(id: string, temporary = false) {
    selectTree(undefined);
    select(id);
    setTabs(prev => prev.includes(id) ? prev : [...prev, id]);
    if (!temporary && !examples[id]) remember(storage.current?.meta.account ?? '', id);
  }

  function close(...ids: string[]) {
    const removed = new Set(ids);
    const next = tabs.filter(t => !removed.has(t) && !data.current[t]?.trashed);
    setTabs(next);
    if (ids.some(id => examples[id])) {
      const remaining = { ...examples };
      for (const id of ids) delete remaining[id];
      setExamples(remaining);
    }
    for (const id of removed) sessions.current.delete(id);
    if (removed.has(selected)) {
      const neighbor = next[tabs.indexOf(selected)] ?? next.at(-1) ?? '';
      selectTree(undefined);
      select(neighbor);
      if (!examples[neighbor]) remember(account, neighbor);
    }
  }

  function publish(next: Library) {
    data.current = next;
    render(next);
  }

  function reconcile(db: LibraryStore, conflicts: Entry[]) {
    const next = { ...db.items };
    for (const e of pending.current.values()) next[e.id] = e;
    publish(next);
    if (conflicts.length) {
      const copy = conflicts.find(e => e.kind === 'file');
      toast.warning('Conflicting edits saved as separate copies', copy && {
        action: { label: 'Open copy', onClick: () => open(copy.id) },
      });
    }
  }

  async function flush() {
    const db = storage.current;
    if (!db || writing.current) return;
    writing.current = true;
    try {
      while (pending.current.size) {
        const batch = [...pending.current.values()];
        const conflicts = await db.commit(data.current, batch);
        for (const e of batch) if (pending.current.get(e.id) === e) pending.current.delete(e.id);
        if (db.items !== data.current || conflicts.length) reconcile(db, conflicts);
      }
      setError('');
      setStatus(db.meta.account ? 'Saved locally · sync pending' : 'Saved locally');
      if (db.meta.account) {
        clearTimeout(timer.current);
        timer.current = setTimeout(sync, 1800);
      }
    } catch (e) {
      setError('Unsaved changes. Export a backup. ' + (e as Error).message);
    } finally {
      writing.current = false;
    }
  }

  function save(...entries: Entry[]) {
    const next = { ...data.current };
    for (const entry of entries) {
      const updated = { ...entry, ...stamp() };
      next[updated.id] = updated;
      pending.current.set(updated.id, updated);
    }
    publish(next);
    setStatus('Saving…');
    void flush();
  }

  function trash(group: (Solution | Folder)[]) {
    save(...group.map(entry => ({ ...entry, trashed: true })));
    close(...group.map(entry => entry.id));
    const removed = new Map(group.map(entry => [entry.id, data.current[entry.id].rev]));
    toast(group.length === 1 ? 'Moved to Trash' : group.length + ' items moved to Trash', {
      action: { label: 'Undo', onClick: () => {
        if (group.some(entry => data.current[entry.id]?.rev !== removed.get(entry.id))) {
          toast('Some items have changed. Restore remaining items from Trash.');
          return;
        }
        const next = { ...data.current };
        const restored = group.map(entry => {
          if (removed.has(entry.parent)) return entry;
          const parent = next[entry.parent]?.trashed ? '' : entry.parent;
          const item = place(next, entry, parent, entry.name, true);
          next[item.id] = item;
          return item;
        });
        save(...restored);
      } },
    });
  }

  function move(id: string, parent: string) {
    const current = data.current[id];
    if (!current || !('parent' in current) || current.trashed) throw Error('This item is no longer available.');
    if (current.parent === parent) return;
    const target = ancestors(data.current, parent).map(f => f.name).join(' / ') || 'Workspace';
    save(place(data.current, current, parent, current.name));
    toast('Moved ' + current.name + ' to ' + target, {
      action: { label: 'Undo', onClick: () => {
        // Undo only the location. Keep any edits made since the move.
        const latest = data.current[id];
        if (!latest || !('parent' in latest) || latest.trashed || latest.parent !== parent) return;
        try { save(place(data.current, latest, current.parent, latest.name)); }
        catch (e) { toast.error((e as Error).message); }
      } },
    });
  }

  async function sync() {
    const db = storage.current;
    if (!db?.meta.account || syncing.current || writing.current || pending.current.size) return;
    syncing.current = true;
    setStatus('Syncing…');
    try {
      const { account, etag, base } = db.meta;
      const remote = await cloud(account, etag);
      if (writing.current || pending.current.size) return;
      const result = remote ? merge(db.items, remote.items, base) : { items: db.items, conflicts: [] };
      const target = result.items;
      const remoteBase = remote ? revisions(remote.items) : base;
      const changed = Object.values(target).some(e => remoteBase[e.id] !== e.rev);
      const before = db.items;
      const uploaded = changed ? await cloud(account, remote?.etag ?? etag, target) : remote;
      if (uploaded) {
        if (writing.current || pending.current.size) return;
        writing.current = true;
        try {
          const latest = merge(db.items, target, revisions(before));
          const entries = Object.values(latest.items).filter(e => db.items[e.id]?.rev !== e.rev);
          const conflicts = await db.commit(latest.items, entries, { etag: uploaded.etag, base: revisions(target) });
          reconcile(db, [...result.conflicts, ...latest.conflicts, ...conflicts]);
        } finally {
          writing.current = false;
          if (pending.current.size) void flush();
        }
      }
      setStatus(db.dirty || pending.current.size ? 'Sync pending' : 'Synced');
    } catch (e) {
      const message = e instanceof TypeError ? 'Could not connect · sync pending' : (e as Error).message;
      setStatus(navigator.onLine ? message : 'Offline · sync pending');
    } finally {
      syncing.current = false;
    }
  }

  useEffect(() => {
    if (!seed) return;
    let cancelled = false;
    async function load(initial: Seed) {
      const db = await LibraryStore.open().catch(() => null);
      if (cancelled) return;
      storage.current = db;
      const local = db?.items ?? {};
      const shared = !!location.hash || location.pathname.startsWith('/p/');
      const starter = importDraft(initial, shared ? 'Shared.cp' : 'main.cp');
      let last = '';
      try { last = localStorage.getItem(lastKey(db?.meta.account ?? '')) ?? ''; } catch { /* Optional */ }
      const files = Object.values(local).filter((e): e is Solution => e.kind === 'file' && !e.trashed);
      const existing = shared ? files.find(f => f.origin === starter.origin)
        : files.find(f => f.id === last) ?? files.sort((a,b) => b.updated - a.updated)[0];
      publish(local);
      if (db) setStatus('Saved locally');
      else setError('Storage unavailable. Export your work before leaving.');
      if (initial.example) example(initial, initial.example + '.cp');
      else if (existing) open(existing.id);
      else if (shared || !Object.keys(local).length) {
        save(place(local, starter, '', starter.name, true));
        open(starter.id);
      }
      setReady(true);
      void sync();
    }
    void load(seed);
    const unload = (e: BeforeUnloadEvent) => {
      if (pending.current.size) { e.preventDefault(); e.returnValue = true; }
    };
    const channel = new BroadcastChannel('cpl-account');
    channel.onmessage = () => location.reload();
    const interval = setInterval(() => { if (document.visibilityState === 'visible') void sync(); }, 60000);
    window.addEventListener('beforeunload', unload);
    const offline = () => {
      if (storage.current?.meta.account) setStatus('Offline · sync pending');
    };
    window.addEventListener('offline', offline);
    window.addEventListener('online', sync);
    window.addEventListener('focus', sync);
    return () => {
      cancelled = true;
      clearTimeout(timer.current);
      channel.close();
      clearInterval(interval);
      window.removeEventListener('beforeunload', unload);
      window.removeEventListener('offline', offline);
      window.removeEventListener('online', sync);
      window.removeEventListener('focus', sync);
    };
  }, [seed]);

  function edit(patch: Partial<Snapshot>) {
    if (examples[selected]) {
      setExamples(prev => prev[selected] ? { ...prev, [selected]: { ...prev[selected], ...patch } } : prev);
      return;
    }
    const current = data.current[selected];
    if (current?.kind !== 'file' || current.trashed) return;
    const latest = current.history[0];
    const record = !latest || Date.now() - latest.time >= 5 * 60_000;
    const updated = { ...(record ? checkpoint(current, 'Autosave') : current), ...patch };
    const p = data.current[current.problem];
    if (p?.kind === 'problem' && p.progress === 'To do' && patch.source !== undefined)
      save(updated, { ...p, progress: 'Tried' });
    else save(updated);
  }

  function example(initial: Seed, name: string) {
    const existing = Object.values(examples).find(e => e.name === name);
    if (existing) return open(existing.id);
    const tab = solution(name, '', { source: initial.src, cases: initial.cases ?? [{ input: initial.in }], brute: '' });
    setExamples(prev => ({ ...prev, [tab.id]: tab }));
    open(tab.id, true);
  }

  function keepExample() {
    const tab = examples[selected];
    if (!tab) return;
    const kept = place(data.current, tab, '', tab.name, true);
    save(kept);
    const remaining = { ...examples };
    delete remaining[selected];
    setExamples(remaining);
    remember(account, selected);
    toast.success('Saved ' + kept.name + ' to your workspace');
  }

  if (file && !sessions.current.has(file.id)) sessions.current.set(file.id, {});
  const draft = file && { file, edit, session: sessions.current.get(file.id)! };
  return { treeId, selectTree, parent, reveal, closed, collapse,
    items, file, tabs, open, close, save, trash, move, example, examples, keepExample, draft, ready, status, error, flush, sync, account, store,
    busy: () => writing.current || syncing.current || !!pending.current.size };
}
export type Workspace = ReturnType<typeof useLibrary>;
