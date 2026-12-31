import type { StructuredData } from 'fumadocs-core/mdx-plugins';
import { getBreadcrumbItems } from 'fumadocs-core/breadcrumb';
import { readFile } from 'node:fs/promises';
import { source } from '@/lib/source';
import { plainMathSpans } from '@/lib/plain-math';
import type { Entry, Hit } from '@/lib/search-client';

type Page = ReturnType<typeof source.getPages>[number];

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

export const revalidate = false;

// Ship only the documents. The worker builds the inverted index once; the
// browser doesn't have to download a second copy of every word and position.
export async function GET() {
  const entries: Record<string, Entry> = JSON.parse(await readFile('generated/search-entries.json', 'utf8'));
  const tree = source.getPageTree();
  const pages = await Promise.all(source.getPages().map(async (page, i) => {
    const { url } = page;
    const page_id = i.toString(36);
    const breadcrumbs = getBreadcrumbItems(url, tree, { includeRoot: true, includeSeparator: true })
      .flatMap(({ name }) => typeof name === 'string' ? [name] : []);
    const hits: Hit[] = [{ id: page_id, page_id, url, type: 'page', content: page.data.title ?? url, breadcrumbs }];
    const add = (type: Hit['type'], content: string, anchor?: string, table?: string, entry?: Entry) =>
      hits.push({ id: `${page_id}-${hits.length}`, page_id, type, content, url: anchor ? `${url}#${anchor}` : url, table, entry });
    const data = await structured(page);
    const { headings, contents } = url.startsWith('/docs/ref/') ? brief(data, url.startsWith('/docs/ref/core/')) : rows(data);
    const description = page.data.description;
    if (description && !contents.some((c) => c.content === description)) add('text', plainMathSpans(description));
    const module = url.match(/^\/docs\/ref\/std\/([^/]+)\/?$/)?.[1];
    const byAnchor = new Map<string, Entry>();
    for (const h of headings) {
      const entry = module ? entries[`${module}.${h.content.replaceAll('`', '')}`] : undefined;
      if (entry) byAnchor.set(h.id, entry);
      add('heading', h.content, h.id, undefined, entry);
    }
    for (const c of contents) {
      add('text', c.content, c.heading, (c as { table?: string }).table, c.heading ? byAnchor.get(c.heading) : undefined);
    }
    return hits;
  }));
  return Response.json(pages.flat());
}
