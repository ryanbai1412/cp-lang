import type { StructuredData } from 'fumadocs-core/mdx-plugins';
import { createFromSource } from 'fumadocs-core/search/server';
import { source } from '@/lib/source';
import { plainMathSpans } from '@/lib/plain-math';
import { tokenizer } from '@/lib/search-client';

type Page = ReturnType<typeof source.getPages>[number];

// Every heading repeats its page id in three places. The id is private to this
// static index; navigation and breadcrumbs use the original URL.
const pageIds = new Map(source.getPages().map((page, i) => [page.url, i.toString(36)]));

async function structured(page: Page): Promise<StructuredData> {
  const data = page.data as { structuredData?: StructuredData | (() => Promise<StructuredData>); load?: () => Promise<{ structuredData: StructuredData }> };
  if (typeof data.structuredData === 'function') return data.structuredData();
  if (data.structuredData) return data.structuredData;
  if (data.load) return (await data.load()).structuredData;
  throw new Error(`search: no structured data for ${page.url}`);
}

// A table cell's content repeats its table's padded header; the row alone,
// spaces squeezed, says the same in a fraction of the index.
// A result's line is plain text, so its math is too: `O(n log n)`, not `\(O(n \log n)\)`.
function row(c: StructuredData['contents'][number]): StructuredData['contents'][number] {
  const content = plainMathSpans(c.content);
  if (!(c as { table?: string }).table) return content === c.content ? c : { ...c, content };
  return { ...c, content: content.split('\n').at(-1)!.replace(/\s+/g, ' ') };
}

// A heading is a result's line too (`Adapters (each makes a view: O(1), lazy)`).
const heads = (data: StructuredData) =>
  data.headings.map((h) => ({ ...h, content: plainMathSpans(h.content) }));

function rows(data: StructuredData): StructuredData {
  return { headings: heads(data), contents: data.contents.map(row) };
}

// Generated reference pages index their headings (one per item), the page
// intro, its "Start here" list and each item's "Elsewhere" row (the names
// other languages use) only: their full text made the index larger than
// the compiler. Core chapters also keep their table rows, where each method
// gets one line.
// A heading repeated on one page (a trait's impls each head their own block)
// finds nothing its first copy doesn't.
function brief(data: StructuredData, tables: boolean): StructuredData {
  const seen = new Set<string>();
  return {
    headings: heads(data).filter((h) => !seen.has(h.content) && seen.add(h.content)),
    contents: data.contents.flatMap((c) => {
      const r = row(c);
      if (!c.heading || c.heading === 'start-here') return [r];
      if ((c as { table?: string }).table && (tables || /^\W*Elsewhere\b/.test(r.content))) return [r];
      return [];
    }),
  };
}

// Search matches `content` only, groups by `page_id` and filters by `tags`
// and `locale`; indexing every url and type for full text as well made a
// third of the index. createFromSource hands `schema` to the database
// (fumadocs-core 16) though its options type doesn't list it.
const fields = { schema: { content: 'string', page_id: 'string', tags: 'enum[]', locale: 'enum' } };

export const revalidate = false;
export const { staticGET: GET } = createFromSource(source, {
  // Results rank by relevance; no query sorts by a field, so skip the sort index.
  sort: { enabled: false },
  ...fields,
  tokenizer,
  async buildIndex(page) {
    const data = await structured(page);
    return {
      id: pageIds.get(page.url) ?? page.url,
      url: page.url,
      title: page.data.title ?? page.url,
      description: page.data.description,
      structuredData: page.url.startsWith('/docs/ref/') ? brief(data, page.url.startsWith('/docs/ref/core/')) : rows(data),
    };
  },
});
