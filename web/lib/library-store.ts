import { openDB, type DBSchema, type IDBPDatabase } from 'idb';
import { backup, merge, readBackup, revisions, type Entry, type Library, type Revisions } from './workspace';

interface Meta {
  account: string;
  etag: string;
  base: Revisions;
  generation: string;
}
interface Database extends DBSchema {
  entries: { key: [string, string]; value: Entry };
  state: { key: string; value: Meta };
}
const empty = (account: string): Meta => ({ account, etag: '', base: {}, generation: crypto.randomUUID() });
const range = (account: string) => IDBKeyRange.bound([account], [account, []]);
const index = (entries: Entry[]) => Object.fromEntries(entries.map(e => [e.id, e]));

export class LibraryStore {
  private constructor(private db: IDBPDatabase<Database>, public meta: Meta, public items: Library) {}

  static async open() {
    const db = await openDB<Database>('cpl-play', 1, {
      upgrade(db) {
        db.createObjectStore('entries');
        db.createObjectStore('state');
      },
    });
    const tx = db.transaction(['entries', 'state'], 'readwrite');
    const state = tx.objectStore('state');
    const meta = await state.get('current') ?? empty('');
    await state.put(meta, 'current');
    const items = index(await tx.objectStore('entries').getAll(range(meta.account)));
    await tx.done;
    return new LibraryStore(db, meta, items);
  }

  get dirty() {
    return Object.values(this.items).some(e => this.meta.base[e.id] !== e.rev);
  }

  // Only changed records cross the IndexedDB boundary while typing. A stale tab
  // must reconcile its pending edits before it can replace another tab's work.
  async commit(next: Library, changes: Entry[], sync?: { etag: string; base: Revisions }) {
    const tx = this.db.transaction(['entries', 'state'], 'readwrite');
    const state = tx.objectStore('state');
    const store = tx.objectStore('entries');
    const current = await state.get('current');
    if (!current || current.account !== this.meta.account) throw Error('Account changed in another tab. Reload to continue.');
    let conflicts: Entry[] = [];
    if (current.generation !== this.meta.generation) {
      const stored = index(await store.getAll(range(current.account)));
      const result = merge(next, stored, revisions(this.items));
      next = result.items;
      conflicts = result.conflicts;
      changes = Object.values(next).filter(e => stored[e.id]?.rev !== e.rev);
    }
    const meta = { ...current, ...sync, generation: crypto.randomUUID() };
    await Promise.all(changes.map(e => store.put(e, [meta.account, e.id])));
    await state.put(meta, 'current');
    await tx.done;
    this.items = next;
    this.meta = meta;
    return conflicts;
  }

  async switchAccount(account: string, entries: Library = {}, etag = '', bringLocal = false) {
    const tx = this.db.transaction(['entries', 'state'], 'readwrite');
    const state = tx.objectStore('state');
    const store = tx.objectStore('entries');
    const current = await state.get('current');
    if (current?.generation !== this.meta.generation) throw Error('Workspace changed. Reload and try again.');
    if (current.account) await store.delete(range(current.account));
    const meta = { ...empty(account), etag, base: revisions(entries) };
    if (account) {
      const items = bringLocal ? merge(this.items, entries, {}).items : entries;
      await Promise.all(Object.values(items).map(e => store.put(e, [account, e.id])));
    }
    await state.put(meta, 'current');
    await tx.done;
  }
}

export async function cloud(account: string, etag = '', items?: Library) {
  const headers = new Headers({ 'X-Workspace': account });
  if (items) {
    headers.set('Content-Type', 'application/json');
    headers.set('If-Match', etag || '*');
  } else if (etag) headers.set('If-None-Match', etag);
  const response = await fetch('/api/library/data/', {
    method: items ? 'PUT' : 'GET', headers, body: items && backup(items), signal: AbortSignal.timeout(15000),
  });
  if (response.status === 304) return;
  if (response.status === 401) throw Error('Sign in again to resume sync');
  if (response.status === 412) throw Error('Another device saved. Retrying…');
  if (response.status === 413) throw Error('Sync limit reached (16 MB). Export a backup.');
  if (!response.ok) throw Error('Sync pending');
  return { etag: response.headers.get('etag') ?? '', items: items ?? readBackup(await response.text()) };
}
