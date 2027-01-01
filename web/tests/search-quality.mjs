// Search quality over the whole std surface (research/polish/PROTOCOL.md, "Lock it in"):
// every std item's name and every alias `cpl doc` gives it (spec/lib/inventory.md) is a query
// whose answer is the item's module page. Runs the site's own static search index, as the
// search dialog does, so it scores ranking as a contestant sees it.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { cplBin } from '../scripts/cpl-bin.mjs';

const out = new URL('../out', import.meta.url).pathname;
const { searchClient, syntax } = await import('../lib/search-client.ts');
const raw = readFileSync(`${out}/api/search`, 'utf8');
const hits = JSON.parse(raw);
const client = searchClient(async () => hits);

const headings = new Set(hits.filter(h => h.type === 'heading').map(h => h.url));
for (const [symbol, example, detail, url] of syntax) {
  assert.ok(headings.has(url), `missing syntax destination ${url}`);
  const results = await client.search(symbol);
  assert.ok(results.some(r => r.url === url && r.content === example && r.detail === detail), symbol);
  assert.ok((await client.search(example)).some(r => r.url === url && r.content === example), example);
}
const codes = readdirSync(`${out}/errors`).filter(name => /^[EWR]\d{4}$/.test(name));
assert.ok(codes.includes('E0311'));
for (const code of codes) {
  for (const query of [code, `error[${code.toLowerCase()}]: extra pasted text`]) {
    const [hit] = await client.search(query);
    assert.equal(hit?.url, `/errors/${code}`, query);
    assert.ok(hit.content && hit.detail, code);
  }
}
console.log(`search-quality: ${syntax.length} syntax examples and ${codes.length} diagnostic pages`);

// A mention elsewhere on the same page can pass the ranking check even
// when the actual entry has lost its aliases or its fragment.
const entries = new Map();
for (const hit of hits) {
  if (!hit.entry) continue;
  const [page, anchor] = hit.url.split('#');
  const key = `${page}:${hit.entry.name}`;
  assert.ok(anchor && hit.type === 'heading', `missing heading for ${key}`);
  assert.ok(!entries.has(key), `duplicate search entry for ${key}`);
  entries.set(key, hit.entry);
}

assert.equal(entries.get('/docs/ref/std/list:List.is_empty')?.call, 'self.is_empty');
assert.equal(entries.get('/docs/ref/std/seq:adjacent')?.call, 'self.adjacent');
assert.equal(entries.get('/docs/ref/std/mod:Mod.zero')?.call, 'Mod.zero');
assert.equal(entries.get('/docs/ref/std/list:List.clear')?.call, 'self.clear()');
assert.match(entries.get('/docs/ref/std/algebra:Semigroup').summary, /associative/i);
const count = entries.get('/docs/ref/std/bag:BucketCount.count');
assert.match(count.summary, /multiplicity/i);
assert.equal(count.cost, 'O(1)');
assert.equal((await client.search('sort in place'))[0]?.url, '/docs/ref/std/seq#sort');

for (const [query, destination] of [
  ['append', 'list#listpush'], ['push_back', 'list#listpush'], ['pop_back', 'list#listpop'],
  ['appendleft', 'deque#dequepush_front'], ['pollFirst', 'deque#dequepop_front'],
  ['isEmpty', 'list#listis_empty'], ['size', 'seq#sizedlen'], ['addAll', 'list#listextend'],
  ['lcp_array', 'strings#suffixarraylcp'], ['min_element', 'seq#min'], ['binary_search', 'seq#bsearch'],
  ['max_element', 'seq#max'], ['partition_point', 'seq#bsearch'], ['binary search on the answer', 'range#first_true'],
  ['tree depth', 'tree#rooteddepth'], ['n choose k mod p', 'mod#combchoose'],
  ['hash bag', 'hashmap#counter'], ['power mod', 'math#pow_mod'],
  ['modular exponentiation', 'math#pow_mod'], ['bitmask subsets', 'subset#subset'], ['print with spaces', 'show#print'],
]) {
  const [hit] = await client.search(query);
  const url = `/docs/ref/std/${destination}`;
  assert.equal(hit?.url, url, `wrong destination for ${query}`);
  const targets = hits.filter((h) => h.entry?.aliases?.includes(query));
  assert.deepEqual(targets.map((h) => h.url), [url], `ambiguous alias ${query}`);
}

// A spelling can have several meanings. Keep every alias beside canonical
// declarations with that name, ahead of partial matches and prose.
const aliasesInIndex = new Map();
for (const hit of hits) {
  for (const alias of hit.entry?.aliases ?? []) {
    if (!aliasesInIndex.has(alias)) aliasesInIndex.set(alias, new Set());
    aliasesInIndex.get(alias).add(hit.url);
  }
}
for (const [alias, targets] of aliasesInIndex) {
  for (const { entry, url } of await client.search(alias)) {
    if (!entry?.aliases?.includes(alias) && entry?.name.toLowerCase() !== alias.toLowerCase()) break;
    targets.delete(url);
  }
  assert.deepEqual([...targets], [], `missing exact results for ${alias}`);
}
for (const query of ['binary search', 'binery search']) {
  const [hit] = await client.search(query);
  assert.equal(hit?.url, '/docs/ref/std/seq#bsearch', `wrong binary search entry for ${query}`);
}

const doc = JSON.parse(execFileSync(cplBin(), ['doc', '--format', 'json', 'std'], { maxBuffer: 1 << 28 }));
// Search groups overloads under one spelling, but a resolved editor link must
// open the particular implementation. links.mjs checks these IDs in the HTML.
const conversions = doc.modules.find((m) => m.name === 'convert').items
  .filter((i) => i.kind === 'impl' && i.name === 'Int')
  .flatMap((i) => i.members.filter((member) => member.name === 'into'));
const definitions = JSON.parse(readFileSync(`${out}/std-docs/definitions/convert.json`, 'utf8'));
assert.ok(conversions.length > 1);
assert.deepEqual(conversions.map(({ definition: { line, character } }) => definitions[`${line}:${character}`]),
  conversions.map((_, i) => i ? `intinto-${i}` : 'intinto'));

const queries = new Map();
const want = (q, page, kind) => {
  // Names and aliases share a namespace: "map" names a sequence operation
  // and is a C++ alias for an ordered map. Keep the hand-written samples
  // independent so adding an alias never removes a task from the score.
  const group = kind === 'name' || kind === 'alias' ? 'library' : kind;
  const key = group + ':' + q.toLowerCase();
  const had = queries.get(key);
  if (had) had.pages.add(page);
  else queries.set(key, { query: q, pages: new Set([page]), kind });
};
for (const m of doc.modules) {
  const page = `/docs/ref/std/${m.name}`;
  const aliases = (item, name) => {
    for (const alias of item.aliases ?? []) {
      want(alias, page, 'alias');
      if (!item.public || item.kind === 'impl') continue;
      const key = `${page}:${name}`;
      assert.ok(entries.get(key)?.aliases?.includes(alias), `missing alias ${alias} for ${key}`);
    }
  };
  for (const item of m.items) {
    aliases(item, item.name);
    for (const mem of item.members ?? []) aliases(mem, `${item.name}.${mem.name}`);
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
  name: { top1: 100, top3: 100, top5: 100 },
  alias: { top1: 100, top3: 100, top5: 100 },
  task: { top1: 80, top3: 100, top5: 100 },
  typo: { top1: 90, top3: 100, top5: 100 },
};
let low = 0;
// A result's line is shown as plain text, so the index holds no raw TeX (`\(O(n \log n)\)`, `$$O(n \log n)$$`).
const tex = raw.match(/.{0,40}(\\\\\(|\$\$).{0,40}/);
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
