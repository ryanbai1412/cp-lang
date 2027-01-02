import { Shortcut } from '@/components/ui/shortcut';
import { rowLayout } from './selection';
import { EditorInput, EditorTextarea } from '@/components/ui/editor-input';
import { Dialog } from 'radix-ui';
import { CheckCircle2, FileCode2, FolderClosed, History, Plus, X } from 'lucide-react';
import { useRef, useState } from 'react';
import { ChoiceSelect } from '@/components/ui/choice-select';
import { Button } from '@/components/ui/button';
import {
  ancestors, capture, checkpoint, contest, folder, linkedContest, linkProblem, mark, place, savedView, solution, webUrl,
  type Entry, type Folder, type Problem, type Snapshot, type Solution,
} from '@/lib/workspace';
import type { Workspace } from './use-library';

export type Action =
  | { title: 'New file'; parent: string; problem?: Problem }
  | { title: 'New folder'; parent: string }
  | { title: 'Command palette' | 'Keyboard shortcuts' }
  | { title: 'New contest' | 'Save problem' | 'Quick open' }
  | { title: 'Save search'; query: string }
  | { title: 'Edit problem'; problem: Problem }
  | { title: 'Folder details'; node: Folder }
  | { title: 'File details' | 'History' | 'Duplicate'; node: Solution }
  | { title: 'Move to'; node: Solution | Folder }
  | { title: 'Rename'; node: Solution | Folder };

const field = 'mt-1 block w-full rounded-md border bg-background px-3 py-2 text-base font-normal sm:text-sm';
const label = (entry: Entry) => entry.kind === 'problem' ? entry.title : entry.name;

function historyParts(snapshot: Snapshot) {
  return {
    Code: snapshot.source,
    Tests: snapshot.cases.map((sample, index) => {
      const expected = sample.expected === undefined ? 'Unchecked' : sample.expected || '(empty)';
      return 'Case ' + (index + 1) + '\nInput\n' + (sample.input || '(empty)') + '\nExpected\n' + expected;
    }).join('\n\n'),
    Brute: snapshot.brute,
    Generator: snapshot.generator ?? '',
  };
}

function CompareVersions({ current, saved }: { current: Snapshot; saved: Snapshot }) {
  const before = historyParts(saved);
  const now = historyParts(current);
  const changes = (Object.keys(now) as (keyof typeof now)[]).filter(key =>
    key === 'Tests' ? JSON.stringify(saved.cases) !== JSON.stringify(current.cases) : now[key] !== before[key]);
  const [part, setPart] = useState(changes[0]);
  if (!changes.length) return <div role="status" className="grid min-h-40 place-content-center justify-items-center gap-2 text-center">
    <CheckCircle2 className="size-5 text-emerald-500" />
    <p className="font-medium">Matches your current file</p>
    <p className="text-xs text-muted-foreground">Choose another version to see changes.</p>
  </div>;
  const active = changes.includes(part) ? part : changes[0];
  return <>
    <div className="flex flex-wrap items-center gap-1">
      <span className="mr-1 text-xs text-muted-foreground">Changed</span>
      {changes.map(key => <Button key={key} type="button" variant="segment" size="xs"
        aria-pressed={key === active} onClick={() => setPart(key)}>{key}</Button>)}
    </div>
    <div className="grid min-w-0 gap-2 md:grid-cols-2">
      {[now, before].map((v, i) => <div key={i} className="min-w-0 rounded-lg border">
        <p className="border-b bg-muted/50 px-3 py-2 text-xs font-medium">{i ? 'Saved version' : 'Current file'}</p>
        <pre tabIndex={0} className="max-h-72 overflow-auto p-3 text-xs">{v[active] || '(empty)'}</pre>
      </div>)}
    </div>
    <div className="flex flex-wrap items-center justify-end gap-2 border-t pt-3">
      <p className="mr-auto text-xs text-muted-foreground">Your current version will be saved before restoring.</p>
      <Button type="submit" size="sm">Restore version</Button>
    </div>
  </>;
}

export type Command = { name: string; shortcut?: string; run: () => void };

function KeyboardShortcuts({ commands }: { commands: Command[] }) {
  const sections = {
    Workspace: [['Command palette', 'Mod+Shift+P'], ...commands.flatMap(c => c.shortcut ? [[c.name, c.shortcut]] : [])],
    Explorer: [
      ['Navigate rows', '↑ ↓ Home End'], ['Expand or collapse', '→ ←'], ['Open', 'Enter'],
      ['Toggle selection', 'Space'], ['Extend selection', 'Shift+↑ ↓'], ['Select all', 'Mod+A'],
      ['Clear selection', 'Esc'], ['Rename or edit problem', 'F2'], ['Move files to Trash', 'Delete'],
      ['Context menu', 'Shift+F10'],
    ],
    Editor: [
      ['Run', 'Mod+Enter'], ['Run active case', 'Mod+Shift+Enter'], ['Select test', 'Alt+1–9'],
      ['Format', 'Shift+Alt+F'], ['Find', 'Mod+F'], ['Toggle comment', 'Mod+/'],
      ['Rename symbol', 'F2'], ['Code actions', 'Mod+.'], ['Outline', 'Mod+Shift+O'],
      ['Find references', 'Shift+F12'], ['Documentation', 'Shift+F1'],
    ],
  };
  return <>{Object.entries(sections).map(([section, rows]) => <section key={section}>
    <h3 className="mb-1 font-medium">{section}</h3>
    {rows.map(([label, combo]) => <div key={label} className="flex justify-between gap-2 py-1 text-xs">
      <span className="text-muted-foreground">{label}</span><Shortcut combo={combo} />
    </div>)}
  </section>)}</>;
}

export function LibraryDialog({ action, ws, commands, dismiss }: { commands: Command[]; action: Action; ws: Workspace; dismiss: (opened?: boolean) => void }) {
  const { items, save, open } = ws;
  const form = useRef<HTMLFormElement>(null);
  const entries = Object.values(items).filter(e => !e.trashed);
  const node = 'node' in action ? items[action.node.id] : undefined;
  const attempt = node?.kind === 'file' ? node : undefined;
  const linked = attempt && items[attempt.problem];
  const problem = 'problem' in action ? action.problem : linked?.kind === 'problem' ? linked : undefined;
  const folders = entries.filter((e): e is Folder => e.kind === 'folder');
  const [byLinks, setByLinks] = useState(true);
  const [cursor, setCursor] = useState(0);
  const [query, setQuery] = useState('');
  const [error, setError] = useState('');
  const [url, setUrl] = useState(problem?.url ?? '');
  let existing: Entry | undefined;
  try { existing = items[linkProblem(url).id]; } catch { /* Still typing */ }
  const matches = entries.filter((e): e is Solution => e.kind === 'file' && e.problem === existing?.id);
  const title = action.title;
  const details = title === 'File details';
  const directory = title === 'Folder details' && node?.kind === 'folder' ? node : undefined;
  const metadata = directory ?? (details ? attempt : problem);
  const editProblem = title === 'Edit problem';
  const newFile = title === 'New file';
  const withName = newFile || title === 'New folder' || title === 'Rename' || title === 'Duplicate';
  const parent = node && 'parent' in node ? node.parent : 'parent' in action ? action.parent : '';
  const nameLabel = title === 'Save search' ? 'Search name' :
    title === 'New folder' || node?.kind === 'folder' ? 'Folder name' : 'File name';
  const destinations = title === 'Move to' ? [
    { id: '', path: 'Workspace' },
    ...folders.map(f => ancestors(items, f.id))
      .filter(path => !path.some(f => f.id === node?.id))
      .map(path => ({ id: path[path.length - 1].id, path: path.map(f => f.name).join(' / ') }))
      .sort((a,b) => a.path.localeCompare(b.path)),
  ].filter(dir => dir.path.toLowerCase().includes(query.trim().toLowerCase())) : [];
  const suggested = node ? label(node) : problem?.title.replace(/^CF /, '').replace(/[\/]/g, '-') ?? '';
  const initialName = title === 'Duplicate' ? suggested.replace(/(\.cp)?$/, ' copy.cp') : suggested;
  const options = entries.filter((e): e is Solution => e.kind === 'file' && e.template);
  const [version, setVersion] = useState<number>();
  const history = attempt ? [...(problem?.accepted ? [problem.accepted] : []), ...attempt.history] : [];
  const selected = history.find(v => v.time === version) ?? history[0];
  const palette = title === 'Command palette';
  const quick = title !== 'Quick open' ? [] : entries.filter((e): e is Solution => e.kind === 'file')
    .sort((a,b) => b.updated - a.updated)
    .filter(e => {
      const linked = items[e.problem];
      const fields = [e.name, e.notes, e.tags, e.problem, ...ancestors(items, e.parent).flatMap(f => [f.name, f.tags, f.notes, f.url])];
      if (linked?.kind === 'problem') fields.push(linked.title, linked.tags, linked.notes);
      return fields.join(' ').toLowerCase().includes(query.trim().toLowerCase());
    });

  const choices = palette ? commands.filter(c => c.name.toLowerCase().includes(query.toLowerCase().trim())) :
    quick.map(f => ({
      name: f.name, path: ancestors(items, f.parent).map(a => a.name).join(' / '),
      run: () => { open(f.id); dismiss(true); },
    }));

  function submit(data: FormData) {
    const get = (key: string) => String(data.get(key) ?? '').trim();
    const name = get('itemName');
    if ((newFile || title === 'New folder') && parent &&
      (items[parent]?.kind !== 'folder' || items[parent].trashed)) {
      throw Error('This folder is no longer available. Close and try again.');
    }
    const template = get('template') === '/' ? undefined : items[get('template')];
    const starter = template?.kind === 'file' ? template : undefined;
    const tags = get('tags');
    const notes = get('notes');
    switch (action.title) {
      case 'New contest': {
        const changes = byLinks
          ? linkedContest(items, get('contest'), get('links'), starter)
          : contest(items, get('contest'), get('indices'), starter);
        save(...changes);
        open(changes.find(e => e.kind === 'file')!.id);
        break;
      }
      case 'New folder': {
        const created = place(items, folder(name), parent, name);
        save(created);
        ws.reveal(parent);
        ws.selectTree(created.id);
        break;
      }
      case 'Save search':
        if (!name || name === '.' || name === '..' || name.length > 180 || /[\\/\x00-\x1f]/.test(name)) throw Error('Choose a short name without slashes.');
        save(savedView(name, action.query));
        break;
      case 'Move to':
        if (!data.has('destination')) return;
        ws.move(action.node.id, get('destination'));
        ws.reveal(get('destination'));
        break;
      case 'Rename':
        if (node && 'parent' in node) save(place(items, node, node.parent, name));
        break;
      case 'Duplicate':
        if (attempt) {
          const parent = get('parent') === '/' ? '' : get('parent');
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
      case 'Folder details': {
        if (!directory) throw Error('This folder is no longer available.');
        const link = get('folderUrl');
        if (link && !webUrl.safeParse(link).success) throw Error('Enter an HTTP or HTTPS URL.');
        save({ ...directory, tags, notes, url: link || undefined });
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
          ws.reveal(parent);
          open(created.id);
        } else if (attempt) {
          save(...changes, { ...attempt, tags, notes, problem: p?.id ?? '', template: !!get('isTemplate') });
        }
        break;
      }
      case 'Command palette':
      case 'Quick open':
        choices[cursor]?.run();
        return;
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
        const field = form.current?.querySelector<HTMLElement>('input:not([type=hidden]):enabled, [role=combobox], textarea:enabled');
        if (field) {
          event.preventDefault();
          field.focus();
        }
      }} aria-describedby={undefined} className={'fixed left-1/2 top-1/2 z-50 max-h-[90dvh] w-[94vw] -translate-x-1/2 -translate-y-1/2 overflow-auto rounded-xl border bg-popover p-5 text-sm text-popover-foreground shadow-xl ' + (title === 'History' ? 'max-w-4xl' : 'max-w-md')}>
        <div className="mb-4 flex items-center justify-between">
          <Dialog.Title className="text-base font-semibold">{title}</Dialog.Title>
          <Dialog.Close asChild><Button type="button" variant="ghost" size="icon-sm" aria-label="Close"><X /></Button></Dialog.Close>
        </div>
        {(newFile || title === 'New folder') && <p className="mb-4 -mt-3 break-words text-xs text-muted-foreground">
          {['Workspace', ...ancestors(items, parent).map(dir => dir.name)].join(' / ')}
        </p>}
        {node && <p className="mb-4 -mt-3 truncate text-xs text-muted-foreground">{label(node)}</p>}
        <form autoComplete="off" ref={form} className="grid grid-cols-1 gap-3" onSubmit={event => {
          event.preventDefault();
          try { submit(new FormData(event.currentTarget, (event.nativeEvent as SubmitEvent).submitter)); } catch (e) { setError((e as Error).message); }
        }}>
          {(withName || title === 'Save search') && <label>{nameLabel}<EditorInput className={field} required name="itemName" defaultValue={initialName}
            placeholder={newFile ? 'main.cp' : ''} onFocus={e => e.target.select()} /></label>}
          {title === 'Duplicate' && <label className="min-w-0">Folder
            <ChoiceSelect className="mt-1 w-full" aria-label="Folder" name="parent" defaultValue={parent || '/'}
              options={[{ value: '/', label: 'Workspace' }, ...folders.filter(f => f.id !== node?.id).map(f => ({
                value: f.id, label: ancestors(items, f.id).map(a => a.name).join(' / '),
              }))]} />
          </label>}
          {title === 'New contest' && <>
            <div className="flex rounded-lg bg-muted p-1">
              {['Problem links', 'Codeforces ID'].map((label, i) =>
                <Button key={label} type="button" size="sm" variant="segment" aria-pressed={byLinks === (i === 0)}
                  className="flex-1" onClick={() => setByLinks(i === 0)}>{label}</Button>)}
            </div>
            <div className={byLinks ? 'grid grid-cols-1 gap-3' : 'hidden'}>
              <label>Contest name<EditorInput className={field} name="contest" disabled={!byLinks} required placeholder="Practice round" /></label>
              <label>Problem links<EditorTextarea className={field + " field-sizing-fixed"} name="links" disabled={!byLinks} rows={4} required
                placeholder={'https://cses.fi/problemset/task/1068/\nhttps://atcoder.jp/contests/abc350/tasks/abc350_a'} /></label>
              <p className="text-xs text-muted-foreground">Paste one link per line from any judge. Files are named A.cp, B.cp and so on in that order.</p>
            </div>
            <div className={byLinks ? 'hidden' : 'grid grid-cols-1 gap-3'}>
              <label>Codeforces contest ID or URL<EditorInput className={field} name="contest" disabled={byLinks} required placeholder="2065" /></label>
              <label>Problem indices<EditorInput className={field} name="indices" disabled={byLinks} required onFocus={e => e.target.select()} defaultValue="A B C D E F" /></label>
              <p className="text-xs text-muted-foreground">Use spaces between indices, including split problems like C1 C2.</p>
            </div>
          </>}
          {(newFile || title === 'New contest') && options.length > 0 && <label className="min-w-0">Template
            <ChoiceSelect className="mt-1 w-full" aria-label="Template" name="template" defaultValue="/"
              options={[{ value: '/', label: 'Blank' }, ...options.map(e => ({ value: e.id, label: e.name }))]} />
          </label>}
          {(details || newFile || title === 'Save problem') && <>
            {details && <p className="text-xs text-muted-foreground">Tags and notes here belong to this file. Edit the problem to share them across attempts.</p>}
            <label>Problem URL<EditorInput autoCapitalize="none" spellCheck={false} className={field} required={title === 'Save problem'} value={url} onChange={e => setUrl(e.target.value)} placeholder="https://cses.fi/problemset/task/1068/" /></label>
            <p className="-mt-2 text-xs text-muted-foreground">Paste a link from any judge or a Codeforces ID like 2065C2.</p>
            {matches.length > 0 && <p className="text-xs text-muted-foreground">Linked attempts · {matches.map(f => f.name).join(', ')}</p>}
          </>}
          {editProblem && problem && <>
            <p className="text-xs text-muted-foreground">Progress, tags and notes apply to every attempt at this problem.</p>
            <label>Title<EditorInput className={field} name="title" defaultValue={problem.title} required /></label>
            <label>Rating<EditorInput type="number" min="0" className={field} name="rating" defaultValue={problem.rating} /></label>
            <label>Progress
              <ChoiceSelect className="mt-1 w-full" aria-label="Progress" name="progress" defaultValue={problem.progress}
                options={['To do', 'Tried', 'Solved'].map(value => ({ value, label: value }))} />
            </label>
          </>}
          {directory && <label>Folder URL
            <EditorInput name="folderUrl" type="url" className={field} defaultValue={directory.url} placeholder="https://atcoder.jp/contests/abc400" />
          </label>}
          {(details || directory || editProblem) && <>
            <label>Tags<EditorInput name="tags" className={field} placeholder="dp, greedy" defaultValue={metadata?.tags} /></label>
            <label>Notes<EditorTextarea name="notes" className={field} rows={3} defaultValue={metadata?.notes} /></label>
          </>}
          {details && <label><input type="checkbox" name="isTemplate" defaultChecked={attempt?.template} /> Use as a template</label>}
          {action.title === 'Move to' && <>
            <EditorInput type="search" aria-label="Find folder" placeholder="Find folder" className={field}
              value={query} onChange={e => setQuery(e.target.value)}
              onKeyDown={event => {
                if (event.key !== 'ArrowDown' && event.key !== 'Enter') return;
                event.preventDefault();
                const first = form.current?.querySelector<HTMLButtonElement>('button[name=destination]:enabled');
                if (event.key === 'Enter') first?.click();
                else first?.focus();
              }} />
            <div tabIndex={0} className="max-h-[45dvh] overflow-auto">
              {destinations.map(dir => <button key={dir.id} type="submit" name="destination" value={dir.id} disabled={dir.id === parent}
                className="flex w-full items-center gap-2 rounded-md p-2 text-left hover:bg-muted disabled:text-muted-foreground">
                <FolderClosed className="size-4 shrink-0" />
                <span className="min-w-0 break-words">{dir.path}</span>
                {dir.id === parent && <span className="ml-auto text-xs">Current</span>}
              </button>)}
              {!destinations.length && <p className="p-2 text-muted-foreground">No matching folders.</p>}
              {!folders.length && <p className="p-2 text-muted-foreground">Create a folder in Files to move this item.</p>}
            </div>
          </>}
          {title === 'Keyboard shortcuts' && <KeyboardShortcuts commands={commands} />}
          {(palette || title === 'Quick open') && <>
            <EditorInput aria-label={palette ? 'Find command' : 'Find file'} className={field} placeholder={palette ? 'Search commands' : 'File, folder, problem or tag'} value={query}
              onChange={e => { setQuery(e.target.value); setCursor(0); }}
              onKeyDown={event => {
                if (!choices.length || !['ArrowDown', 'ArrowUp'].includes(event.key)) return;
                event.preventDefault();
                const delta = event.key === 'ArrowDown' ? 1 : -1;
                const index = (cursor + delta + choices.length) % choices.length;
                setCursor(index);
                form.current?.querySelectorAll('[data-result]')[index]?.scrollIntoView({ block: 'nearest' });
              }} />
            <p className="hidden text-xs text-muted-foreground sm:block">↑ ↓ to select · Enter to open · Esc to close</p>
            {choices.length === 0 && <p>{palette ? 'No commands found' : 'No files found'}</p>}
            <div tabIndex={0} className="grid max-h-[50dvh] min-w-0 grid-cols-1 overflow-y-auto">
              {choices.map((choice, index) => <button data-result="" aria-current={index === cursor}
                className={rowLayout + ' aria-current:bg-muted'} type="button" key={index}
                onMouseMove={() => setCursor(index)} onFocus={() => setCursor(index)}
                onClick={choice.run}>
                {'path' in choice && <FileCode2 className="size-4 shrink-0 text-muted-foreground" />}
                <span className="truncate">{choice.name}</span>
                <span className="ml-auto truncate text-xs text-muted-foreground">
                  {'path' in choice ? choice.path : choice.shortcut && <Shortcut combo={choice.shortcut} />}
                </span>
              </button>)}
            </div>
          </>}
          {title === 'History' && attempt && <div className="grid min-w-0 gap-4 sm:grid-cols-[12rem_minmax(0,1fr)]">
            <div className="flex min-w-0 flex-col gap-2">
              <Button type="button" size="sm" variant="outline" onClick={() => {
                const next = checkpoint(attempt, 'Checkpoint');
                save(next);
                setVersion(next.history[0].time);
              }}><Plus />Save checkpoint</Button>
              {selected && <div tabIndex={0} aria-label="Saved versions" className="max-h-36 overflow-y-auto sm:max-h-[52dvh]">
                {history.map(v => <button type="button" key={v.time} aria-pressed={v === selected}
                  className="grid w-full grid-cols-1 gap-1 rounded-md px-3 py-2 text-left text-xs hover:bg-muted/60 aria-pressed:bg-muted"
                  onClick={() => setVersion(v.time)}>
                  <span className="truncate font-medium">{v === problem?.accepted ? 'Marked solved · ' + v.label : v.label}</span>
                  <time className="text-muted-foreground">{new Date(v.time).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}</time>
                </button>)}
              </div>}
            </div>
            <div className="flex min-w-0 flex-col gap-3">
              {selected ? <CompareVersions key={selected.time} current={attempt} saved={selected} /> :
                <div className="grid min-h-40 place-content-center justify-items-center gap-2 text-center">
                  <History className="size-5 text-muted-foreground" />
                  <p>No saved versions yet</p>
                  <p className="text-xs text-muted-foreground">Save a checkpoint to return to this version later.</p>
                </div>}
            </div>
          </div>}
          {error && <p role="alert" className="text-destructive">{error}</p>}
          {!palette && title !== 'Keyboard shortcuts' && title !== 'History' && title !== 'Quick open' && title !== 'Move to' && <div className="flex flex-wrap justify-end gap-2 border-t pt-3">
            <Dialog.Close asChild><Button type="button" variant="ghost">Cancel</Button></Dialog.Close>
            <Button>{title.startsWith('New') ? 'Create' : 'Save'}</Button>
          </div>}
        </form>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
