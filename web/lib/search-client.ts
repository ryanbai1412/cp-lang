import { components, create, getByID, load, search } from 'zbsearch';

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
type Hit = { id: string; page_id: string; type: Kind; content: string; url: string; breadcrumbs?: string[]; table?: string };
export type Result = { id: string; type: Kind; content: string; url: string; breadcrumbs?: string[]; table?: string };

const PER_PAGE = 8;
const PAGES = 20;

export function searchClient(fetchIndex: () => Promise<unknown> = async () => (await fetch('/api/search')).json()) {
  let db: Promise<ReturnType<typeof create>> | undefined;
  const open = () =>
    (db ??= fetchIndex().then((data) => {
      const d = create({ schema: { _: 'string' }, components: { tokenizer } });
      load(d, data as Parameters<typeof load>[1]);
      return d;
    }));
  return {
    deps: [],
    async search(query: string): Promise<Result[]> {
      if (!query.trim()) return [];
      const d = await open();
      // A word the index has never seen is a typo (`dijkstar`, `fenwik`): search again letting
      // each word be an edit or two away, more for a longer word.
      const exact = { term: query, properties: ['content'] as ['content'], limit: 2000 };
      const longest = Math.max(0, ...(await unseen(d, query)).map((w) => w.length));
      const found = await search(d, longest ? { ...exact, tolerance: longest >= 7 ? 2 : 1 } : exact);
      const name = plain(query);
      // A page that defines the query (a heading spelling it, or an item's Elsewhere row listing
      // it) outranks one that only mentions it; a heading containing it comes next. The defining
      // hit leads its page's hits, so the result opens on the item.
      const score = new Map<string, number>();
      const pages = new Map<string, Hit[]>();
      for (const { document } of found.hits) {
        const hit = document as unknown as Hit;
        const s = defines(hit, name);
        if (s > (score.get(hit.page_id) ?? 0)) score.set(hit.page_id, s);
        const hits = pages.get(hit.page_id) ?? [];
        pages.set(hit.page_id, hits);
        if (hit.type === 'page') continue;
        if (s === 2) hits.unshift(hit);
        else if (hits.length < PER_PAGE) hits.push(hit);
        if (hits.length > PER_PAGE) hits.pop();
      }
      const ranked = [...pages].sort(([a], [b]) => (score.get(b) ?? 0) - (score.get(a) ?? 0)).slice(0, PAGES);
      return ranked.flatMap(([id, hits]) => {
        const page = getByID(d, id) as unknown as Hit | undefined;
        if (!page) return [];
        const head = { id, type: 'page' as const, content: page.content, breadcrumbs: page.breadcrumbs, url: page.url };
        return [head, ...hits.map((h) => ({ id: String(h.id), type: h.type, content: h.content, breadcrumbs: h.breadcrumbs, url: h.url, table: h.table }))];
      });
    },
  };
}

/** The query's words of four letters or more that no indexed document contains. */
const count = search as unknown as (d: unknown, params: object) => Promise<{ count: number }>;
async function unseen(d: ReturnType<typeof create>, query: string): Promise<string[]> {
  const words = tokenizer.tokenize(query).filter((w) => w.length >= 4);
  const counts = await Promise.all(words.map(async (w) => (await count(d, { term: w, properties: ['content'], limit: 1, exact: true })).count));
  return words.filter((_, i) => counts[i] === 0);
}

/** Lower case, no backticks, `_` and `-` as spaces: `z_function` reads as `z function`. */
const plain = (s: string) => s.replaceAll('`', '').toLowerCase().replace(/[_-]+/g, ' ').replace(/\s+/g, ' ').trim();

/** Equal but for spaces: `rolling hash` is `RollingHash`. */
const same = (a: string, b: string) => a.replaceAll(' ', '') === b.replaceAll(' ', '');

/** 2 when `hit` defines `name` (a heading spelling it, or an Elsewhere row listing it), 1 when a
 * heading contains it, else 0. */
function defines(hit: Hit, name: string): number {
  if (hit.type === 'heading') {
    const h = plain(hit.content);
    return same(h, name) ? 2 : name.length > 2 && h.includes(name) ? 1 : 0;
  }
  if (!/^\W*\**Elsewhere\b/.test(hit.content.replace(/^\|\s*/, ''))) return 0;
  return [...hit.content.matchAll(/`([^`]+)`/g)].some((m) => same(plain(m[1]), name)) ? 2 : 0;
}

