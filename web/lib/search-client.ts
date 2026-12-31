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
      const found = await search(d, { term: query, properties: ['content'], limit: 2000 });
      const name = query.trim().toLowerCase();
      const exact = new Set<string>();
      const pages = new Map<string, Hit[]>();
      for (const { document } of found.hits) {
        const hit = document as unknown as Hit;
        if (hit.type === 'heading' && hit.content.replaceAll('`', '').toLowerCase() === name) exact.add(hit.page_id);
        const hits = pages.get(hit.page_id) ?? [];
        pages.set(hit.page_id, hits);
        if (hits.length < PER_PAGE && hit.type !== 'page') hits.push(hit);
      }
      const ranked = [...pages].sort(([a], [b]) => Number(exact.has(b)) - Number(exact.has(a))).slice(0, PAGES);
      return ranked.flatMap(([id, hits]) => {
        const page = getByID(d, id) as unknown as Hit | undefined;
        if (!page) return [];
        const head = { id, type: 'page' as const, content: page.content, breadcrumbs: page.breadcrumbs, url: page.url };
        return [head, ...hits.map((h) => ({ id: String(h.id), type: h.type, content: h.content, breadcrumbs: h.breadcrumbs, url: h.url, table: h.table }))];
      });
    },
  };
}
