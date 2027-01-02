import { z } from 'zod';
import { MAX_CASES } from './cases.ts';

const name = z.string().trim().min(1).max(180).refine(s => !/[\\/\x00-\x1f]/.test(s) && s !== '.' && s !== '..');
const cases = z.array(z.object({ input: z.string(), expected: z.string().optional() })).min(1).max(MAX_CASES);
const snapshot = z.object({ source: z.string(), cases, brute: z.string(), generator: z.string().optional() });
const version = snapshot.extend({ time: z.number(), label: z.string() });
const base = z.object({ id: z.string().min(1), rev: z.string(), updated: z.number(), pinned: z.boolean(), trashed: z.boolean() });
const metadata = { tags: z.string(), notes: z.string() };
const path = { name, parent: z.string() };
export const webUrl = z.url({ protocol: /^https?$/ });
const problem = base.extend({
  kind: z.literal('problem'), ...metadata, title: z.string(), url: webUrl,
  rating: z.number().optional(), progress: z.enum(['To do', 'Tried', 'Solved']), queued: z.boolean(),
  accepted: version.extend({ file: z.string() }).optional(),
});
const file = base.extend({
  kind: z.literal('file'), ...path, ...metadata, ...snapshot.shape,
  problem: z.string(), template: z.boolean(), history: z.array(version),
  starter: snapshot.optional(), origin: z.string().optional(),
});
const entry = z.discriminatedUnion('kind', [
  file, problem, base.extend({ kind: z.literal('folder'), ...path,
    tags: metadata.tags.optional(), notes: metadata.notes.optional(), url: webUrl.optional() }),
  base.extend({ kind: z.literal('view'), name, query: z.string() }),
]);
export type Entry = z.infer<typeof entry>;
export type Solution = z.infer<typeof file>;
export type Problem = z.infer<typeof problem>;
export type Folder = Extract<Entry, { kind: 'folder' }>;
export type Snapshot = z.infer<typeof snapshot>;
export type Library = Record<string, Entry>;
export type Revisions = Record<string, string>;
export const blank = (): Snapshot => ({ source: '', cases: [{ input: '' }], brute: '' });
export const stamp = () => ({ updated: Date.now(), rev: crypto.randomUUID() });
const fresh = () => ({ ...stamp(), id: crypto.randomUUID(), pinned: false, trashed: false });
export const folder = (name: string, parent = ''): Folder => ({ ...fresh(), kind: 'folder', name, parent });
export const savedView = (name: string, query: string): Entry => ({ ...fresh(), kind: 'view', name, query });
export function solution(name: string, parent = '', initial = blank()): Solution {
  return { ...fresh(), kind: 'file', name, parent, tags: '', notes: '', problem: '', history: [], template: false,
    ...capture(initial), starter: capture(initial) };
}
export function capture({ source, cases, brute, generator }: Snapshot): Snapshot {
  return { source, cases, brute, generator };
}
export function checkpoint(file: Solution, label: string): Solution {
  const saved = { ...capture(file), label, time: Date.now() };
  // Automatic edits must never evict an explicit checkpoint.
  let automatic = 0;
  let manual = 0;
  const history = [saved, ...file.history].filter(v =>
    v.label === 'Checkpoint' ? ++manual <= 30 : ++automatic <= 30);
  return { ...file, history };
}
export function mark(p: Problem, progress: Problem['progress'], attempt?: Solution): Problem {
  if (progress !== 'Solved') return { ...p, progress, accepted: undefined };
  const accepted = attempt && attempt.problem === p.id
    ? { ...capture(attempt), time: Date.now(), label: attempt.name, file: attempt.id } : p.accepted;
  return { ...p, progress, queued: false, accepted };
}

export function linkProblem(input: string): Problem {
  const text = input.trim();
  let cf: string[] | null = /^(?:cf\s*)?(\d+)\s*([a-z]\d*)$/i.exec(text);
  let url: URL;
  try {
    url = new URL(cf ? 'https://codeforces.com/' : text);
    if (!['https:', 'http:'].includes(url.protocol) || url.username || url.password) throw Error();
  } catch {
    throw Error('Enter a full problem URL such as https://cses.fi/problemset/task/1068/');
  }
  if (!cf && /^(?:www\.)?codeforces\.com$/i.test(url.hostname)) {
    cf = /^\/(?:contest\/(\d+)\/problem|problemset\/problem\/(\d+))\/([a-z]\d*)\/?$/i.exec(url.pathname);
    if (!cf) throw Error('Use the Codeforces problem URL, including the letter.');
    cf = [cf[0], cf[1] || cf[2], cf[3]];
  }
  const task = url.hostname === 'atcoder.jp' && /^\/contests\/[^/]+\/tasks\/([^/]+)\/?$/.exec(url.pathname);
  const cses = url.hostname === 'cses.fi' && /^\/problemset\/task\/(\d+)\/?$/.exec(url.pathname);
  let title = cf ? 'CF ' + cf[1] + cf[2].toUpperCase() : url.hostname + url.pathname;
  if (task) title = 'AtCoder ' + task[1];
  if (cses) title = 'CSES ' + cses[1];
  const href = cf ? 'https://codeforces.com/contest/' + cf[1] + '/problem/' + cf[2].toUpperCase() : url.href;
  return { ...fresh(), id: 'problem:' + href, kind: 'problem', url: href, title, progress: 'To do',
    queued: false, tags: '', notes: '' };
}

export function ancestors(items: Library, parent: string): Folder[] {
  const result: Folder[] = [];
  const seen = new Set<string>();
  while (parent) {
    const node = items[parent];
    if (!node || node.kind !== 'folder' || seen.has(parent)) throw Error('Choose a folder outside this folder.');
    seen.add(parent);
    result.unshift(node);
    parent = node.parent;
  }
  return result;
}

export function place<T extends Solution | Folder>(items: Library, node: T, parent: string, input: string, unique = false): T {
  if (ancestors(items, parent).some(a => a.id === node.id || a.trashed)) throw Error('Choose a different folder.');
  const taken = new Set<string>();
  for (const e of Object.values(items)) {
    if ('parent' in e && e.parent === parent && e.id !== node.id && !e.trashed) taken.add(e.name.toLowerCase());
  }
  return { ...node, parent, name: availableName(input, taken, unique), trashed: false };
}

function availableName(input: string, taken: Set<string>, unique: boolean) {
  const parsed = name.safeParse(input);
  if (!parsed.success) throw Error('Use 1–180 characters without slashes or control characters.');
  let candidate = parsed.data;
  let i = 2;
  while (taken.has(candidate.toLowerCase())) {
    if (!unique) throw Error('That name is already in use here.');
    const ext = parsed.data.endsWith('.cp') ? '.cp' : '';
    candidate = parsed.data.slice(0, ext ? -3 : undefined).slice(0, 155) + ' (' + i++ + ')' + ext;
  }
  return candidate;
}

export function contest(items: Library, input: string, indices: string, template?: Solution) {
  const id = /^(?:https?:\/\/(?:www\.)?codeforces\.com\/contest\/)?(\d+)\/?$/i.exec(input.trim())?.[1];
  const letters = indices.toUpperCase().trim().split(/[,\s]+/);
  if (!id || !letters.every(i => /^[A-Z]\d*$/.test(i)) || new Set(letters).size !== letters.length)
    throw Error('Enter a Codeforces contest ID and unique indices like A B C1 C2.');
  return contestFiles(items, 'CF ' + id, letters.map(index => linkProblem(id + index)), letters, template);
}

export function linkedContest(items: Library, name: string, input: string, template?: Solution) {
  const problems = input.trim().split(/\s+/).map(linkProblem);
  const names = problems.map((_, i) => i < 26 ? String.fromCharCode(65 + i) : String(i + 1));
  return contestFiles(items, name, problems, names, template);
}

function contestFiles(items: Library, name: string, problems: Problem[], names: string[], template?: Solution) {
  if (new Set(problems.map(p => p.id)).size !== problems.length) throw Error('Each problem should appear only once.');
  const dir = place(items, folder(name), '', name);
  const changes: Entry[] = [dir];
  for (const [i, p] of problems.entries()) {
    if (!items[p.id]) changes.push(p);
    changes.push({ ...solution(names[i] + '.cp', dir.id, template), problem: p.id });
  }
  return changes;
}

export function backup(items: Library) {
  return JSON.stringify({ version: 1, entries: Object.values(items) });
}
export function readBackup(text: string): Library {
  const { entries } = z.object({ version: z.literal(1), entries: z.array(entry) }).parse(JSON.parse(text));
  const items: Library = Object.create(null);
  for (const e of entries) {
    if (items[e.id] || e.id in Object.prototype) throw Error('Invalid or repeated identifier.');
    items[e.id] = e;
  }
  for (const e of entries) {
    if ('parent' in e) ancestors(items, e.parent);
    if (e.kind === 'file' && e.problem && items[e.problem]?.kind !== 'problem') throw Error('Missing problem.');
  }
  return items;
}

export function revisions(items: Library): Revisions {
  return Object.fromEntries(Object.values(items).map(e => [e.id, e.rev]));
}

// Entries are retained in Trash so an absent ID always means "never seen here".
// Preserve concurrent work as a separately editable copy, including its cases.
export function merge(local: Library, remote: Library, base: Revisions) {
  const items = { ...remote };
  const conflicts: Entry[] = [];
  for (const e of Object.values(local)) {
    const other = remote[e.id];
    if (!other || other.rev === base[e.id]) items[e.id] = e;
    else if (e.rev !== base[e.id] && other.rev !== e.rev) {
      const copy = { ...e, ...fresh() };
      if (copy.kind === 'problem') copy.title += ' (conflict)';
      else copy.name = copy.name.slice(0, 160) + ' (conflict)';
      items[copy.id] = copy;
      conflicts.push(copy);
    }
  }
  // Independent moves can create a cycle or put work under a deleted folder.
  // Reserve names in merge order without copying and scanning the tree per entry.
  const occupied = new Map<string, Set<string>>();
  for (const e of Object.values(items)) {
    if (!('parent' in e) || e.trashed) continue;
    let parent = e.parent;
    try {
      if (ancestors(items, parent).some(a => a.trashed)) parent = '';
    } catch { parent = ''; }
    const taken = occupied.get(parent) ?? new Set<string>();
    const name = availableName(e.name, taken, true);
    taken.add(name.toLowerCase());
    occupied.set(parent, taken);
    if (name !== e.name || parent !== e.parent) items[e.id] = { ...e, parent, name, ...stamp() };
  }
  return { items, conflicts };
}
