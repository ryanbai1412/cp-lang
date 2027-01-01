import { components, create, getByID, insertMultiple, search } from 'zbsearch';

// The default word splitter keeps `SortedBag.last_true` whole, so a search for
// `last_true` missed every method; index each dotted name by its last part.
// The owner's own heading already finds `SortedBag`, and keeping the whole
// dotted name as well (a word per member) pushed the index over its size cap.
// The search dialog splits the query the same way (below), or
// `collections.Counter` finds nothing.
const words = components.tokenizer.createTokenizer({ language: 'multilingual' });
export const tokenizer = {
  language: words.language,
  normalizationCache: words.normalizationCache,
  tokenize(raw: string, language?: string, prop?: string, withCache?: boolean) {
    const tokens = words.tokenize(raw, language, prop, withCache);
    return tokens.map((t) => (t.includes('.') ? (t.split('.').filter(Boolean).at(-1) ?? t) : t));
  },
};

// Fumadocs' static client ranks pages by word score alone, so `first` ties
// across the eight pages with a `X.first` heading and the one sorting first
// (std/bag) wins. This client ranks a page whose heading is the query itself
// (`first`, `SortedBag.first`) above the rest, then by each page's best hit.
type Kind = 'page' | 'heading' | 'text';
export type Hit = { id: string; page_id: string; type: Kind; content: string; url: string; breadcrumbs?: string[]; table?: string; entry?: Entry; detail?: string };
export type Entry = { name: string; kind?: 'struct' | 'enum' | 'type' | 'trait'; aliases?: string[]; summary?: string; call?: string; gives?: string; cost?: string };
export type Result = Omit<Hit, 'page_id'> & { alias?: string };

const PER_PAGE = 8;
const PAGES = 20;
const EXACT_HEADING = 2;
const EXACT_ENTRY = 3;

// Word tokenization loses the distinction between e.g. .. and ..=.
// Keep the runnable spelling beside its explanation and destination.
const control = '/docs/guides/types-and-control#';
const indices = '/docs/guides/indices#';
const operators = control + 'operators-and-compound-updates';
const optional = control + 'tropical-optionals-t';
const ranges = indices + 'ranges-open-ends-and-slices';
const memo = '/docs/guides/testing#memoization-with-memo';
export const syntax: [symbol: string, example: string, explanation: string, url: string][] = [
  ['mut', 'let ans = mut dp[x]', 'Give a cell a local name. Updates to ans write directly to dp[x].', '/docs/guides/borrowing#update-a-cell-by-name'],
  ['pass', 'if done: ()', 'Use () for an empty branch, like pass in Python.', control + 'control-flow-pattern-matching-and-functions'],
  ['=>', 'x => x * 2', 'A lambda takes x and returns twice its value.', control + 'loops-parallel-assignment-and-closures'],
  ['=>', 'Event.Open(x) => active += 1', 'A match arm runs when its pattern matches.', control + 'pattern-matching-match-and-if-let--while-let'],
  ['..', '0..n', 'Half-open range. Includes 0 and excludes n.', ranges],
  ['..=', '1..=n', 'Inclusive range. Includes both 1 and n.', ranges],
  ['[n]', 'let a: [n]Int = read()', 'Read n integers indexed from 0 to n − 1.', indices + 'structural-range-arrays-0nt-nt-0kt'],
  ['in', 'i in a', 'Test a set, subset, map key or range. For a list, use a.contains(i) to scan in O(n).', control + 'membership'],
  ['not in', 'i not in a', 'Test for absence from a set, subset, map or range.', control + 'membership'],
  ['.contains', 'xs.contains(i)', 'On a list or array, scan for i in O(n). On a set, use i in xs.', control + 'membership'],
  ['subset of', '(a & b) == a', 'Every member of a also belongs to b. For two Subset masks this takes O(1).', control + 'membership'],
  ['?', '?Int', 'An integer or None.', optional],
  ['!', 'opt!', 'Take the value. Traps on None.', optional],
  ['??', 'opt ?? 0', 'Use the value when present and 0 when it is None.', optional],
  ['??=', 'p ??= init', 'Evaluate and store init only when p is None.', control + 'lifting-rules-and-guardrails'],
  ['min=', 'best min= cand', 'Keep the smaller value.', operators],
  ['max=', 'best max= cand', 'Keep the larger value.', operators],
  ['**', '2 ** k', 'Raise 2 to the power k.', operators],
  ['&', 'a & b', 'Bitwise AND. For two Subset masks, keep the members common to both.', indices + 'domain-vs-type-subset-intersection'],
  ['|', 'a | b', 'Bitwise OR. For two Subset masks, take their union.', operators],
  ['^', 'a ^ b', 'Bitwise XOR. Use ** for exponentiation.', operators],
  ['@memo', '@memo(array)', 'Cache calls in a dense table indexed by the arguments.', memo],
  ['@memo', '@memo(map)', 'Cache calls in a hash table for sparse or unbounded keys.', memo],
  ['@!multitest', '@!multitest', 'Read the test count and run the program once per case.', '/docs/guides/io-and-formatting#single-test-vs-multitest'],
];

// Recognize short snippets before tokenizing. Anchor the whole expression
// so a question or a loop containing "in" still gets ordinary search.
function syntaxKey(query: string): string {
  const membership = /^\w+ (in|not in) \w+(?:\s*\.\.=?\s*\w+)?$/.exec(query);
  if (membership) return membership[1];
  if (/^(?:\w+ )?(?:is )?(?:a )?subset of(?: \w+)?$/.test(query)) return 'subset of';
  if (/^\w+\.contains\(\w+\)$/.test(query)) return '.contains';
  if (/^\[\w+\]\w+$/.test(query)) return '[n]';
  if (/^(?:\w+|\([^()]*\))\s*=>/.test(query)) return '=>';
  const binary = /^\w+\s*(\.\.=?|\?\?=?|\*\*|[&|^])\s*\w+$/.exec(query);
  return binary?.[1] ?? query;
}

function syntaxRows(query: string): Result[] {
  const symbol = syntaxKey(query);
  return syntax.flatMap(([key, content, detail, url]) =>
    key === symbol || content.toLowerCase() === query ? [{ id: content, type: 'heading' as const, content, detail, url }] : []);
}

// Exact codes and diagnostic titles stay out of fuzzy matching. A mistyped
// code must never suggest a different error as if it were the same one.
function diagnosticRows(diagnostics: Map<string, Hit>, query: string): Result[] | undefined {
  const codes = query.match(/\b[ewr]\d{4}\b/gi);
  if (codes) {
    const unique = new Set(codes.map(code => code.toUpperCase()));
    return [...unique].flatMap(code => diagnostics.get(code) ?? []);
  }
  // The editor also lets a user copy just the message, without its code.
  if (/\bdoes not implement\b|\bin is for sets, maps and ranges\b/.test(query)) {
    const hit = diagnostics.get('E0606');
    if (hit) return [hit];
  }
  if (/^@memo (spells its table|can't remember|has nothing to remember)/.test(query)) {
    const hit = diagnostics.get('E0311');
    if (hit) return [hit];
  }
  const matching = [...diagnostics.values()].filter(h => h.content.toLowerCase() === query);
  return matching.length ? matching : undefined;
}

async function index(hits: Hit[]) {
  const d = create({ schema: { content: 'string' } as const, sort: { enabled: false }, components: { tokenizer } });
  const diagnostics = new Map<string, Hit>();
  const docs: Hit[] = [];
  for (const hit of hits) {
    if (hit.url.startsWith('/errors/')) diagnostics.set(hit.id, hit);
    else docs.push(hit);
  }
  await insertMultiple(d, docs.map((hit) => hit.entry?.aliases
    ? { ...hit, content: [hit.entry.name, ...hit.entry.aliases].join(' ') }
    : hit));
  return { d, diagnostics };
}

export function searchClient(fetchIndex: () => Promise<Hit[]> = async () => {
  const res = await fetch('/api/search');
  if (!res.ok) throw new Error(`Search unavailable (${res.status})`);
  return res.json();
}) {
  let db: ReturnType<typeof index> | undefined;
  const open = () => db ??= fetchIndex().then(index).catch((error) => {
    db = undefined;
    throw error;
  });
  return {
    open,
    async search(query: string): Promise<Result[]> {
      if (!query.trim()) return [];
      const literal = query.replaceAll('`', '').trim().replace(/\s+/g, ' ').toLowerCase();
      // "sort in place" names a mutating operation, even though it has
      // the same three-word shape as a membership expression.
      const operation = /^(\w+) in place$/i.exec(query.trim())?.[1];
      const cards = operation ? [] : syntaxRows(literal);
      if (cards.length) return cards;
      const { d, diagnostics } = await open();
      const errors = diagnosticRows(diagnostics, literal);
      if (errors) return errors;
      // A word the index has never seen is run together (`prefixsum`) or a typo (`binery`):
      // search for its respelling, so the ranking below sees the name meant. A word still
      // unseen may be an edit or two away, more for a longer word.
      const term = operation ?? query;
      const said = (await respell(d, term)) ?? term;
      const q = unfilled(said);
      const exact = { term: q, properties: ['content'] as ['content'], limit: 2000 };
      const longest = Math.max(0, ...(await unseen(d, q)).map((w) => w.length));
      const found = await search(d, longest ? { ...exact, tolerance: tolerance(longest) } : exact);
      // A heading is matched as written, filler and all: `Read the input`.
      const name = plain(said);
      // A page that defines the query (by name or alias) outranks one that
      // only mentions it; a heading containing it comes next. The defining
      // hit leads its page's hits, so the result opens on the item.
      const score = new Map<string, number>();
      const pages = new Map<string, Hit[]>();
      const definitions: { hit: Hit; score: number }[] = [];
      const url = new Map<string, string>();
      for (const { document } of found.hits) {
        const hit = document as unknown as Hit;
        url.set(hit.page_id, hit.url);
        const s = definitionScore(hit, name, said);
        const best = score.get(hit.page_id) ?? 0;
        if (s > best) score.set(hit.page_id, s);
        const hits = pages.get(hit.page_id) ?? [];
        pages.set(hit.page_id, hits);
        if (s >= EXACT_ENTRY) {
          // Show all meanings of "map" together, before a module's partial
          // matches can fill the list with unrelated implementations.
          definitions.push({ hit, score: s });
          continue;
        }
        if (hit.type === 'page') continue;
        if (s >= EXACT_HEADING && s > best) hits.unshift(hit);
        else if (hits.length < PER_PAGE) hits.push(hit);
        if (hits.length > PER_PAGE) hits.pop();
      }
      // At equal score the std and guide pages that hold or teach an item come before the spec,
      // and the spec's library pages last: they list std's items by what they are called
      // elsewhere, so the inventory matches every alias.
      const lists = (id: string) => {
        const u = url.get(id) ?? '';
        return u.startsWith('/docs/ref/lib/') ? 2 : u.startsWith('/docs/ref/std/') || u.startsWith('/docs/guides/') ? 0 : 1;
      };
      const ranked = [...pages]
        .sort(([a], [b]) => (score.get(b) ?? 0) - (score.get(a) ?? 0) || lists(a) - lists(b))
        .slice(0, PAGES);
      const exactRows = definitions.sort((a, b) => b.score - a.score).map(({ hit }) => result(hit, name));
      const related = ranked.flatMap(([id, hits]) => {
        const page = getByID(d, id) as unknown as Hit | undefined;
        if (!page) return [];
        if ((score.get(id) ?? 0) < EXACT_ENTRY) return [page, ...hits].map(h => result(h, name));
        // Keep other "Start here" recommendations, skipping the synopsis
        // of a declaration we already showed from this module.
        const repeated = (h: Hit) => h.url.endsWith('#start-here') &&
          definitions.some(({ hit }) => hit.page_id === id && h.content.startsWith(`\`${hit.entry?.name}\`:`));
        return hits.filter(h => !repeated(h)).map(h => result(h, name));
      });
      return [...exactRows, ...related];
    },
  };
}

function result(hit: Hit, name: string): Result {
  const { id, type, content, breadcrumbs, url, table, entry } = hit;
  if (!entry) return { id: String(id), type, content, breadcrumbs, url, table };
  return { id: String(id), type, content: entry.name, url, entry, alias: matchedAlias(entry, name) };
}

type Db = Awaited<ReturnType<typeof index>>['d'];

// Articles name nothing, and as search terms they match a prefix of nearly every word (`a` of
// `add`, `and`, `array`), so `read a grid` ranked Fenwick first. Longer filler (`the`, `my`)
// stays: guides are phrased with it (`Read the input`). A longer query keeps its articles too:
// there they weigh little, and a guide's sentence matches the phrase as written (`check my
// solution against a brute force`).
const FILLER = new Set(['a', 'an', 'i']);

/** `query` less its articles when they are most of it: one to three other words. */
export function unfilled(query: string): string {
  const kept = query.split(/\s+/).filter((w) => w && !FILLER.has(w.toLowerCase()));
  return kept.length && kept.length <= 3 ? kept.join(' ') : query;
}
const run = search as unknown as (d: unknown, params: object) => Promise<{ count: number; hits: { document: { content?: string } }[] }>;
// zbsearch's `exact` compares case-sensitively (`pmultiset` misses `PMultiset`), so a word is
// seen when a hit for it holds it as a whole word.
const seen = async (d: Db, w: string) =>
  (await run(d, { term: w, properties: ['content'], limit: 30 })).hits.some(({ document }) => tokenizer.tokenize(document.content ?? '').includes(w));
const tolerance = (len: number) => (len >= 7 ? 2 : 1);

/** The query's words of four letters or more that no indexed document contains. */
async function unseen(d: Db, query: string): Promise<string[]> {
  const words = tokenizer.tokenize(query).filter((w) => w.length >= 4);
  const known = await Promise.all(words.map((w) => seen(d, w)));
  return words.filter((_, i) => !known[i]);
}

/** The query with each unseen word split into two seen ones (`prefixsum`: `prefix sum`) or
 * respelled as the indexed word nearest it (`binery`: `binary`); undefined when none is. */
async function respell(d: Db, query: string): Promise<string | undefined> {
  const words = tokenizer.tokenize(query);
  const missing = new Set(await unseen(d, query));
  if (!missing.size) return undefined;
  const out = await Promise.all(words.map(async (w) => (missing.has(w) ? ((await split(d, w)) ?? (await nearest(d, w)) ?? w) : w)));
  return out.some((w, i) => w !== words[i]) ? out.join(' ') : undefined;
}

/** `w` as two seen words of three letters or more, the most even split first. */
async function split(d: Db, w: string): Promise<string | undefined> {
  const cuts = Array.from({ length: Math.max(0, w.length - 5) }, (_, i) => i + 3)
    .sort((a, b) => Math.abs(2 * a - w.length) - Math.abs(2 * b - w.length));
  for (const at of cuts) {
    const [a, b] = [w.slice(0, at), w.slice(at)];
    if ((await seen(d, a)) && (await seen(d, b))) return `${a} ${b}`;
  }
  return undefined;
}

/** The indexed word nearest `w` within its tolerance, the commoner among the nearest. */
async function nearest(d: Db, w: string): Promise<string | undefined> {
  const tol = tolerance(w.length);
  const { hits } = await run(d, { term: w, properties: ['content'], tolerance: tol, limit: 200 });
  const tally = new Map<string, number>();
  for (const { document } of hits)
    for (const t of new Set(tokenizer.tokenize(document.content ?? '')))
      if (Math.abs(t.length - w.length) <= tol) tally.set(t, (tally.get(t) ?? 0) + 1);
  let best: [string, number, number] | undefined;
  for (const [t, n] of tally) {
    const e = edits(t, w);
    if (e === 0) return undefined;
    if (e > tol) continue;
    if (!best || e < best[1] || (e === best[1] && n > best[2])) best = [t, e, n];
  }
  return best?.[0];
}

/** Edit distance counting a swap of neighbours as one edit (`djikstra` is one from `dijkstra`). */
function edits(a: string, b: string): number {
  const d = Array.from({ length: a.length + 1 }, (_, i) => Array.from({ length: b.length + 1 }, (_, j) => (i === 0 ? j : j === 0 ? i : 0)));
  for (let i = 1; i <= a.length; i++)
    for (let j = 1; j <= b.length; j++) {
      d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
    }
  return d[a.length][b.length];
}

/** Lower case, no backticks, `_` and `-` as spaces: `z_function` reads as `z function`. */
const plain = (s: string) => s.replaceAll('`', '').toLowerCase().replace(/[_-]+/g, ' ').replace(/\s+/g, ' ').trim();

/** Equal but for spaces: `rolling hash` is `RollingHash`. */
const same = (a: string, b: string) => a.replaceAll(' ', '') === b.replaceAll(' ', '');

function matchedAlias(entry: Entry, name: string) {
  if (same(plain(entry.name), name)) return undefined;
  return entry.aliases?.find((alias) => same(plain(alias), name));
}

/** An exact spelling (`Lift` vs `lift`) beats a normalized name or alias,
 * which beats a guide heading with that name, then a partial heading. */
function definitionScore(hit: Hit, name: string, said: string): number {
  if (hit.type !== 'heading') return 0;
  if (hit.entry?.name === said.trim()) {
    // A type seen in an editor hint (Gen, Window) before an unrelated
    // trait of the same name. Preserve exact case over either (gen).
    return hit.entry.kind && hit.entry.kind !== 'trait' ? 5 : 4;
  }
  const h = plain(hit.entry?.name ?? hit.content);
  if (same(h, name) || (hit.entry && matchedAlias(hit.entry, name))) return hit.entry ? EXACT_ENTRY : EXACT_HEADING;
  return name.length > 2 && h.includes(name) ? 1 : 0;
}
