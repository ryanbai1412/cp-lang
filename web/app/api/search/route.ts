import type { StructuredData } from 'fumadocs-core/mdx-plugins';
import { getBreadcrumbItems } from 'fumadocs-core/breadcrumb';
import { readFile } from 'node:fs/promises';
import { source } from '@/lib/source';
import { shown } from '@/lib/errors';
import { plainMathSpans } from '@/lib/plain-math';
import type { Entry, Hit } from '@/lib/search-client';

type Page = ReturnType<typeof source.getPages>[number];

async function structured(page: Page): Promise<StructuredData> {
  // In preview, index the generated Markdown without loading all the
  // rendered reference modules into the dev server at once.
  if (process.env.NEXT_PUBLIC_PLAY_PREVIEW && page.url.startsWith('/docs/ref/')) {
    const { structure } = await import('fumadocs-core/mdx-plugins/remark-structure');
    const { frontmatter } = await import('fumadocs-core/content/md/frontmatter');
    return structure(frontmatter(await page.data.getText('raw')).content);
  }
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

// Generated references index headings, the intro and "Start here". Library
// headings carry aliases directly from cpl doc. Core chapters keep their tables.
// A heading repeated on one page (a trait's impls each head their own block)
// finds nothing its first copy doesn't.
function brief(data: StructuredData, tables: boolean): StructuredData {
  const seen = new Set<string>();
  return {
    headings: heads(data).filter((h) => !seen.has(h.content) && seen.add(h.content)),
    contents: data.contents.flatMap((c) => {
      const r = row(c);
      if (!c.heading || c.heading === 'start-here') return [r];
      if (tables && (c as { table?: string }).table) return [r];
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
    for (const h of headings) {
      const entry = module ? entries[`${module}.${h.content.replaceAll('`', '')}`] : undefined;
      add('heading', h.content, h.id, undefined, entry);
    }
    for (const c of contents) {
      add('text', c.content, c.heading, (c as { table?: string }).table);
    }
    return hits;
  }));
  const diagnostics: Hit[] = shown().map(({ code, title, summary }) => ({
    id: code, page_id: code, url: `/errors/${code}`, type: 'page',
    content: title.replaceAll('`', ''), detail: summary.replaceAll('`', ''),
  }));
  return Response.json([...pages.flat(), ...diagnostics]);
}
