import { Dialog } from 'radix-ui';
import { X } from 'lucide-react';
import { useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import {
  ancestors, capture, checkpoint, contest, folder, linkProblem, mark, place, savedView, solution,
  type Entry, type Folder, type Problem, type Solution,
} from '@/lib/workspace';
import type { Workspace } from './use-library';

export type Action =
  | { title: 'New file'; parent?: string; problem?: Problem }
  | { title: 'New folder'; parent?: string }
  | { title: 'New contest' | 'Save problem' | 'Quick open' }
  | { title: 'Save search'; query: string }
  | { title: 'Edit problem'; problem: Problem }
  | { title: 'File details' | 'History' | 'Duplicate'; node: Solution }
  | { title: 'Rename or move'; node: Solution | Folder };

const field = 'mt-1 block w-full rounded-md border bg-background px-3 py-2 text-base font-normal sm:text-sm';
const label = (entry: Entry) => entry.kind === 'problem' ? entry.title : entry.name;

export function LibraryDialog({ action, ws, dismiss }: { action: Action; ws: Workspace; dismiss: (opened?: boolean) => void }) {
  const { items, save, open } = ws;
  const form = useRef<HTMLFormElement>(null);
  const entries = Object.values(items).filter(e => !e.trashed);
  const node = 'node' in action ? items[action.node.id] : undefined;
  const attempt = node?.kind === 'file' ? node : undefined;
  const linked = attempt && items[attempt.problem];
  const problem = 'problem' in action ? action.problem : linked?.kind === 'problem' ? linked : undefined;
  const folders = entries.filter((e): e is Folder => e.kind === 'folder');
  const [cursor, setCursor] = useState(0);
  const [query, setQuery] = useState('');
  const [error, setError] = useState('');
  const [url, setUrl] = useState(problem?.url ?? '');
  let existing: Entry | undefined;
  try { existing = items[linkProblem(url).id]; } catch { /* Still typing */ }
  const matches = entries.filter((e): e is Solution => e.kind === 'file' && e.problem === existing?.id);
  const title = action.title;
  const details = title === 'File details';
  const editProblem = title === 'Edit problem';
  const newFile = title === 'New file';
  const withName = newFile || title === 'New folder' || title === 'Rename or move' || title === 'Duplicate';
  const parent = node && 'parent' in node ? node.parent : 'parent' in action ? action.parent : '';
  const suggested = node ? label(node) : problem?.title.replace(/^CF /, '').replace(/[\/]/g, '-') ?? '';
  const initialName = title === 'Duplicate' ? suggested.replace(/(\.cp)?$/, ' copy.cp') : suggested;
  const options = entries.filter((e): e is Solution => e.kind === 'file' && e.template);
  const [version, setVersion] = useState(0);
  const history = attempt ? [...(problem?.accepted ? [problem.accepted] : []), ...attempt.history] : [];
  const selected = history[version];
  const quick = entries.filter((e): e is Solution => e.kind === 'file')
    .sort((a,b) => b.updated - a.updated)
    .filter(e => {
      const linked = items[e.problem];
      const fields = [e.name, e.notes, e.tags, e.problem, ...ancestors(items, e.parent).map(f => f.name)];
      if (linked?.kind === 'problem') fields.push(linked.title, linked.tags, linked.notes);
      return fields.join(' ').toLowerCase().includes(query.trim().toLowerCase());
    });

  function submit(data: FormData) {
    const get = (key: string) => String(data.get(key) ?? '').trim();
    const name = get('name');
    const parent = get('parent');
    const template = items[get('template')];
    const starter = template?.kind === 'file' ? template : undefined;
    const tags = get('tags');
    const notes = get('notes');
    switch (action.title) {
      case 'New contest': {
        const changes = contest(items, get('contest'), get('indices'), starter);
        save(...changes);
        open(changes.find(e => e.kind === 'file')!.id);
        break;
      }
      case 'New folder':
        save(place(items, folder(name), parent, name));
        break;
      case 'Save search':
        if (!name || name === '.' || name === '..' || name.length > 180 || /[\\/\x00-\x1f]/.test(name)) throw Error('Choose a short name without slashes.');
        save(savedView(name, action.query));
        break;
      case 'Rename or move':
        if (node && 'parent' in node) save(place(items, node, parent, name));
        break;
      case 'Duplicate':
        if (attempt) {
          const copy = { ...solution(name, parent, attempt), problem: attempt.problem, tags: attempt.tags, notes: attempt.notes };
          save(place(items, copy, parent, name));
          open(copy.id);
        }
        break;
      case 'Edit problem': {
        const current = items[action.problem.id];
        if (current?.kind !== 'problem') return;
        const progress = get('progress') as Problem['progress'];
        const updated = progress === current.progress ? current : mark(current, progress, ws.file);
        save({ ...updated, tags, notes, title: get('title') || current.title, rating: get('rating') ? Number(get('rating')) : undefined });
        break;
      }
      case 'Save problem':
      case 'File details':
      case 'New file': {
        const p = url.trim() ? linkProblem(url) : undefined;
        const changes: Entry[] = p && !items[p.id] ? [p] : [];
        if (action.title === 'Save problem') {
          if (!p) throw Error('Enter a problem.');
          const previous = items[p.id];
          save({ ...(previous?.kind === 'problem' ? previous : p), queued: true });
          break;
        }
        if (action.title === 'New file') {
          const path = name.endsWith('.cp') ? name : name + '.cp';
          if (!name) throw Error('Name your file.');
          const created = place(items, solution(path, parent, starter), parent, path);
          save(...changes, { ...created, problem: p?.id ?? '' });
          open(created.id);
        } else if (attempt) {
          save(...changes, { ...attempt, tags, notes, problem: p?.id ?? '', template: !!get('isTemplate') });
        }
        break;
      }
      case 'Quick open':
        if (!quick.length) return;
        open((quick[cursor] ?? quick[0]).id);
        break;
      case 'History':
        if (selected && attempt) save({ ...checkpoint(attempt, 'Before restore'), ...capture(selected) });
        break;
    }
    dismiss(['New file', 'New contest', 'Duplicate', 'Quick open'].includes(title));
  }

  return <Dialog.Root open onOpenChange={value => { if (!value) dismiss(); }}>
    <Dialog.Portal>
      <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
      <Dialog.Content tabIndex={0} onOpenAutoFocus={event => {
        const field = form.current?.querySelector<HTMLElement>('input, select, textarea');
        if (field) {
          event.preventDefault();
          field.focus();
        }
      }} aria-describedby={undefined} className={'fixed left-1/2 top-1/2 z-50 max-h-[90dvh] w-[94vw] -translate-x-1/2 -translate-y-1/2 overflow-auto rounded-xl border bg-popover p-5 text-sm text-popover-foreground shadow-xl ' + (title === 'History' ? 'max-w-4xl' : 'max-w-md')}>
        <div className="mb-4 flex items-center justify-between">
          <Dialog.Title className="text-base font-semibold">{title}</Dialog.Title>
          <Dialog.Close aria-label="Close"><X size={17} /></Dialog.Close>
        </div>
        <form ref={form} className="grid grid-cols-1 gap-3" onSubmit={event => {
          event.preventDefault();
          try { submit(new FormData(event.currentTarget)); } catch (e) { setError((e as Error).message); }
        }}>
          {(withName || title === 'Save search') && <label>Name<input className={field} required name="name" defaultValue={initialName}
            placeholder={newFile ? 'main.cp' : ''} onFocus={e => e.target.select()} /></label>}
          {withName && <label>Folder<select className={field} name="parent" defaultValue={parent}>
            <option value="">Workspace</option>
            {folders.filter(f => f.id !== node?.id).map(f => <option key={f.id} value={f.id}>{ancestors(items, f.id).map(a => a.name).join(' / ')}</option>)}
          </select></label>}
          {title === 'New contest' && <>
            <label>Codeforces contest ID or URL<input className={field} name="contest" required placeholder="2065" /></label>
            <label>Problem indices<input className={field} name="indices" required defaultValue="A B C D E F" /></label>
          </>}
          {(newFile || title === 'New contest') && options.length > 0 && <label>Template<select className={field} name="template">
            <option value="">Blank</option>{options.map(e => <option value={e.id} key={e.id}>{e.name}</option>)}
          </select></label>}
          {(details || newFile || title === 'Save problem') && <>
            <label>Problem URL or Codeforces ID<input className={field} value={url} onChange={e => setUrl(e.target.value)} placeholder="2065C2" /></label>
            {matches.length > 0 && <p className="text-xs text-muted-foreground">Linked attempts · {matches.map(f => f.name).join(', ')}</p>}
          </>}
          {editProblem && problem && <>
            <label>Title<input className={field} name="title" defaultValue={problem.title} required /></label>
            <label>Rating<input type="number" min="0" className={field} name="rating" defaultValue={problem.rating} /></label>
            <label>Progress<select name="progress" className={field} defaultValue={problem.progress}>
              {['To do', 'Tried', 'Solved'].map(s => <option key={s}>{s}</option>)}
            </select></label>
          </>}
          {(details || editProblem) && <>
            <label>Tags<input name="tags" className={field} placeholder="dp, greedy" defaultValue={(details ? attempt : problem)?.tags} /></label>
            <label>Notes<textarea name="notes" className={field} rows={3} defaultValue={(details ? attempt : problem)?.notes} /></label>
          </>}
          {details && <label><input type="checkbox" name="isTemplate" defaultChecked={attempt?.template} /> Use as a template</label>}
          {title === 'Quick open' && <>
            <input aria-label="Find file" className={field} placeholder="File, folder, problem or tag" value={query}
              onChange={e => { setQuery(e.target.value); setCursor(0); }}
              onKeyDown={event => {
                if (!quick.length || !['ArrowDown', 'ArrowUp'].includes(event.key)) return;
                event.preventDefault();
                const delta = event.key === 'ArrowDown' ? 1 : -1;
                const index = (cursor + delta + quick.length) % quick.length;
                setCursor(index);
                form.current?.querySelectorAll('[data-result]')[index]?.scrollIntoView({ block: 'nearest' });
              }} />
            {quick.length === 0 && <p>No files found</p>}
            {quick.map((f, index) => <button data-result="" aria-current={index === cursor}
              className="truncate rounded px-2 py-1 text-left hover:bg-muted aria-current:bg-muted"  type="button" key={f.id}
              onClick={() => { open(f.id); dismiss(true); }}>{[...ancestors(items, f.parent), f].map(a => a.name).join(' / ')}</button>)}
          </>}
          {title === 'History' && attempt && <>
            <Button type="button" variant="outline" onClick={() => save(checkpoint(attempt, 'Checkpoint'))}>Save checkpoint</Button>
            {selected ? <>
              <select className={field} aria-label="Version" value={version} onChange={e => setVersion(Number(e.target.value))}>
                {history.map((v, i) => <option key={i} value={i}>{v === problem?.accepted && 'Accepted · '}{v.label} · {new Date(v.time).toLocaleString()}</option>)}
              </select>
              <div className="grid min-w-0 gap-2 sm:grid-cols-2">
                {[attempt, selected].map((v,i) => <div key={i} className="min-w-0">{i ? 'Saved' : 'Current'}
                  <pre tabIndex={0} className="mt-2 max-h-72 overflow-auto rounded-md bg-muted p-3 text-xs">{v.source}</pre></div>)}
              </div>
            </> : <p>No snapshots yet.</p>}
          </>}
          {error && <p role="alert" className="text-destructive">{error}</p>}
          {title !== 'Quick open' && <Button disabled={title === 'History' && !selected}>
            {title === 'History' ? 'Restore code, cases and stress setup' : title.startsWith('New') ? 'Create' : 'Save'}
          </Button>}
        </form>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
