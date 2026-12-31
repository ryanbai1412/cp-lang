// Search quality over the whole std surface (research/polish/PROTOCOL.md, "Lock it in"):
// every std item's name and every alias `cpl doc` gives it (spec/lib/inventory.md) is a query
// whose answer is the item's module page. Runs the site's own static search index, as the
// search dialog does, so it scores ranking as a contestant sees it.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { cplBin } from '../scripts/cpl-bin.mjs';

const out = new URL('../out', import.meta.url).pathname;
const { searchClient } = await import('../lib/search-client.ts');
const client = searchClient(async () => JSON.parse(readFileSync(`${out}/api/search`, 'utf8')));

const doc = JSON.parse(execFileSync(cplBin(), ['doc', '--format', 'json', 'std'], { maxBuffer: 1 << 28 }));
const queries = new Map();
const want = (q, page, kind) => {
  const key = q.toLowerCase();
  const had = queries.get(key);
  if (had) had.pages.add(page);
  else queries.set(key, { query: q, pages: new Set([page]), kind });
};
for (const m of doc.modules) {
  const page = `/docs/ref/std/${m.name}`;
  for (const item of m.items) {
    for (const a of item.aliases ?? []) want(a, page, 'alias');
    for (const mem of item.members ?? []) for (const a of mem.aliases ?? []) want(a, page, 'alias');
    if (item.public && /^[A-Za-z]\w*$/.test(item.name)) want(item.name, page, 'name');
  }
}
for (const line of readFileSync(new URL('search-golden.tsv', import.meta.url), 'utf8').split('\n')) {
  if (!line.trim() || line.startsWith('#')) continue;
  const [kind, query, pages] = line.split('\t');
  for (const page of pages.split(' ')) want(query, page, kind);
}

const TOP = 5;
const scores = {};
const misses = [];
for (const { query, pages, kind } of queries.values()) {
  const got = await client.search(query);
  const ranked = [...new Set((got ?? []).map((r) => r.url.split('#')[0]))].slice(0, TOP);
  const rank = ranked.findIndex((p) => pages.has(p));
  const s = (scores[kind] ??= { queries: 0, top1: 0, top3: 0, top5: 0 });
  s.queries++;
  if (rank === 0) s.top1++;
  if (rank >= 0 && rank < 3) s.top3++;
  if (rank >= 0) s.top5++;
  if (rank !== 0) misses.push({ kind, query, rank, want: [...pages], got: ranked });
}
for (const [kind, s] of Object.entries(scores)) {
  const pct = (n) => `${((100 * n) / s.queries).toFixed(1)}%`;
  console.log(`search-quality: ${kind}: ${s.queries} queries, top-1 ${pct(s.top1)}, top-3 ${pct(s.top3)}, top-${TOP} ${pct(s.top5)}`);
}
// The floor each score holds; raise it as ranking improves, never lower it.
const FLOOR = {
  name: { top1: 99, top3: 100, top5: 100 },
  alias: { top1: 99, top3: 100, top5: 100 },
  task: { top1: 80, top3: 100, top5: 100 },
  typo: { top1: 90, top3: 100, top5: 100 },
};
let low = 0;
// A result's line is shown as plain text, so the index holds no raw TeX (`\(O(n \log n)\)`, `$$O(n \log n)$$`).
const tex = readFileSync(`${out}/api/search`, 'utf8').match(/.{0,40}(\\\\\(|\$\$).{0,40}/);
if (tex) {
  console.error(`search-quality: the index holds raw TeX, shown as is in a result: ${tex[0]}`);
  low++;
}
for (const [kind, f] of Object.entries(FLOOR)) {
  const s = scores[kind];
  for (const k of ['top1', 'top3', 'top5'].filter((k) => k in f)) {
    const n = s[k];
    if ((100 * n) / s.queries < f[k]) {
      console.error(`search-quality: ${kind} ${k} fell below its floor of ${f[k]}%`);
      low++;
    }
  }
}
const report = process.env.SEARCH_MISSES;
if (report) writeFileSync(report, JSON.stringify(misses, null, 1));
if (low) {
  for (const m of misses.toSorted((a, b) => (b.rank < 0) - (a.rank < 0)).slice(0, 20)) console.error(`  ${m.kind} ${JSON.stringify(m.query)} (rank ${m.rank}): want ${m.want[0]}, got ${m.got.join(' ') || 'nothing'}`);
  process.exit(1);
}
