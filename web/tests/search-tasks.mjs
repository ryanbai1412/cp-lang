// handbook/guidelines/site-checklist.md site/R18: a contestant who describes
// the task, not the item's name, finds the item in the first results.
import { existsSync } from 'node:fs';
import assert from 'node:assert/strict';
import { base, done, open, until } from './browser.mjs';

// Task phrasing -> the pages that answer it (any one counts): the std module
// or the topic page in /docs/ref/lib.
const tasks = [
  ['binary search on the answer', ['/docs/ref/std/range']],
  ['prefix sums', ['/docs/ref/std/prefix', '/docs/ref/lib/ops-ranges', '/docs/ref/lib/sequence-patterns']],
  ['range sum with point updates', ['/docs/ref/std/fenwick', '/docs/ref/std/segtree', '/docs/ref/lib/ops-ranges']],
  ['range update and range query', ['/docs/ref/std/lazy', '/docs/ref/std/segtree', '/docs/ref/lib/ops-ranges']],
  ['union find', ['/docs/ref/std/dsu', '/docs/ref/lib/graphs-trees', '/docs/ref/lib/containers']],
  ['shortest path', ['/docs/ref/std/graph', '/docs/ref/lib/graphs-trees']],
  ['minimum spanning tree', ['/docs/ref/std/graph', '/docs/ref/std/dsu', '/docs/ref/lib/graphs-trees']],
  ['maximum flow', ['/docs/ref/std/flow', '/docs/ref/lib/flows']],
  ['grid bfs', ['/docs/guides/recipes', '/docs/ref/std/grid', '/docs/ref/std/graph']],
  ['topological sort with cycle check', ['/docs/guides/recipes', '/docs/ref/std/graph']],
  ['lowest common ancestor', ['/docs/ref/std/tree', '/docs/ref/lib/graphs-trees']],
  ['modular inverse', ['/docs/ref/std/mod', '/docs/ref/std/math', '/docs/ref/lib/math']],
  ['polynomial multiplication', ['/docs/ref/std/ntt', '/docs/ref/std/poly', '/docs/ref/lib/math']],
  ['priority queue', ['/docs/ref/std/heap', '/docs/ref/lib/containers']],
  ['sliding window maximum', ['/docs/ref/std/window', '/docs/ref/std/deque', '/docs/ref/lib/sequence-patterns', '/docs/ref/lib/ops-ranges']],
  ['convex hull', ['/docs/ref/std/geometry', '/docs/ref/lib/geometry']],
  ['string hashing', ['/docs/ref/std/strings', '/docs/ref/lib/strings']],
  ['range minimum query', ['/docs/ref/std/sparse', '/docs/ref/std/segtree', '/docs/ref/lib/ops-ranges']],
  ['dp over subsets', ['/docs/ref/std/subset', '/docs/ref/std/dp', '/docs/ref/lib/search-dp']],
  ['ordered multiset', ['/docs/ref/std/bag', '/docs/ref/lib/containers']],
  ['hash map', ['/docs/ref/std/hashmap', '/docs/ref/lib/containers']],
  ['matrix exponentiation', ['/docs/ref/std/matrix', '/docs/ref/lib/math']],
  ['random numbers', ['/docs/ref/std/rand', '/docs/ref/lib/random-stress']],
  ['read the input', ['/docs/ref/std/io', '/docs/guides/io-and-formatting']],
  ['offline range queries', ['/docs/ref/std/mo', '/docs/ref/lib/ops-ranges']],
  ['merge overlapping intervals', ['/docs/ref/std/interval', '/docs/ref/lib/containers', '/docs/ref/lib/ops-ranges']],
  ['gcd', ['/docs/ref/std/math', '/docs/ref/lib/math']],
  ['bfs on a grid', ['/docs/ref/std/grid', '/docs/ref/lib/graphs-trees']],
  ['knapsack', ['/docs/ref/std/dp', '/docs/ref/lib/search-dp']],
  ['check my solution against a brute force', ['/docs/guides/stress', '/docs/ref/lib/random-stress']],
  ['convert from c++', ['/docs/guides/cpp-guide']],
  // A name from another language finds the std spelling (spec/lib/inventory.md).
  ['lower_bound', ['/docs/ref/std/seq', '/docs/ref/std/bag', '/docs/ref/std/prefix']],
  ['unordered_map', ['/docs/ref/std/hash', '/docs/ref/std/hashmap']],
  ['unordered_multiset', ['/docs/ref/std/hashmap']],
  ['hash bag', ['/docs/ref/std/hashmap']],
  ['count occurrences', ['/docs/ref/std/hashmap', '/docs/ref/std/bag']],
  ['grid graph', ['/docs/ref/std/grid', '/docs/ref/std/graph']],
];
const TOP = 5;
// An answer page that no longer exists fails here, so this list can't go stale.
const out = new URL('../out', import.meta.url).pathname;
const gone = [...new Set(tasks.flatMap(([, want]) => want))].filter((u) => !existsSync(`${out}${u}.html`) && !existsSync(`${out}${u}/index.html`));
if (gone.length) {
  console.error(`search-tasks: answer pages not in the site: ${gone.join(' ')}`);
  done(1);
}

const { page, errors } = await open();
await page.goto(base + '/docs/guides/tour');
await page.getByRole('button', { name: /^Search/ }).first().click();
const box = page.getByRole('combobox', { name: 'Search' });
const misses = [];
let shown = '';
for (const [query, want] of tasks) {
  await box.fill(query);
  // The answer to this query, not the list still showing the last one's.
  let urls = [];
  const fresh = async () => {
    urls = await page.locator('[role=option][data-url]').evaluateAll((os) => os.map((o) => o.dataset.url));
    return urls.length && urls.join() !== shown;
  };
  await until(fresh, shown ? 3000 : 10000);
  shown = urls.join();
  const pages = [...new Set(urls.map((url) => url.split('#')[0]))].slice(0, TOP);
  const rank = pages.findIndex((p) => want.some((w) => p === w || p.startsWith(w + '/')));
  if (rank < 0) misses.push(query);
  console.log(`${rank < 0 ? 'MISS' : `#${rank + 1}  `} ${query}${rank < 0 ? `  (got ${pages.join(' ') || 'nothing'})` : ''}`);
}
console.log(`search-tasks: ${tasks.length - misses.length} of ${tasks.length} task phrasings find their page in the top ${TOP}`);
if (misses.length) {
  console.error(`search-tasks: missed: ${misses.join('; ')}`);
  done(1);
}
const first = page.locator('[role=option][data-url]').first();
async function checkEntry(query, anchor, ...expected) {
  await box.fill(query);
  const matches = await until(async () => {
    const row = await first.textContent();
    return (await first.getAttribute('data-url'))?.endsWith(anchor) && expected.every((part) => row.includes(part));
  }, 3000);
  assert.ok(matches, `${query}: expected ${anchor} with ${expected}; saw ${await first.textContent()}`);
  assert.equal(await first.evaluate((el) => el.scrollWidth > el.clientWidth), false, `${query}: clipped row`);
}
await checkEntry('=>', '#loops-parallel-assignment-and-closures', 'x => x * 2');
await checkEntry('pass', '#control-flow-pattern-matching-and-functions', 'if done: ()');
await checkEntry('mut', '#update-a-cell-by-name', 'let ans = mut dp[x]');
await checkEntry('..=', '#ranges-open-ends-and-slices', '1..=n');
await checkEntry('??', '#tropical-optionals-t', 'opt ?? 0');
await checkEntry('i in a', '#membership', 'a.contains(i)', 'O(n)');
if (process.env.SEARCH_SHOTS) await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/membership.png` });
await checkEntry('subset of', '#membership', '(a & b) == a', 'O(1)');
await checkEntry('`@memo` spells its table: write `@memo(array)` or `@memo(map)`', '/errors/E0311', '@memo(map)');
await checkEntry('`in` is for sets, maps and ranges', '/errors/E0606', 'E0606');
await checkEntry('error[E0311]: bare @memo', '/errors/E0311', 'E0311', '@memo(array)');
await checkEntry('does not implement Show', '/errors/E0606', 'E0606', 'Missing trait implementation');
await checkEntry('Gen', '/seq#gen', 'lazy sequence', 'List(g)');
await checkEntry('gen', '/rand#gen', 'gen()');
await checkEntry('Tree', '/graph#tree', 'pairs of vertices');
await checkEntry('Row', '/seq#row', 'indexed by column');
await checkEntry('lower_bound', '/seq#first_ge', 'lower_bound', 'self.first_ge(target)', '?K', 'O(log n)');
if (process.env.SEARCH_SHOTS) await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/search-alias.png` });
await checkEntry('bisect_left', '/seq#first_ge', 'bisect_left', 'first element at least the target');
await checkEntry('ArrayList', '/list#list', 'ArrayList', 'List', 'growable');
await checkEntry('push_back', '/list#listpush', 'push_back', 'self.push(');
await checkEntry('appendleft', '/deque#dequepush_front', 'appendleft', 'self.push_front(');
await checkEntry('Paths.dist', '/graph#pathsdist', 'field · O(1)', 'self.dist', '[V]?W');
await checkEntry('Paths.path', '/graph#pathspath', 'self.path(t)', '?List<V>', 'O(path length)');
await page.setViewportSize({ width: 390, height: 844 });
await page.emulateMedia({ colorScheme: 'dark' });
await checkEntry('map', '/seq#map', 'calls f on every read', 'self.map(f)');
const top = await page.locator('[role=option][data-url]').evaluateAll(rows => rows.slice(0, 3).map(row => row.dataset.url));
assert.deepEqual(top, ['/docs/ref/std/seq#map', '/docs/ref/std/map#map', '/docs/ref/std/bag#sortedmap']);
if (process.env.SEARCH_SHOTS) await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/map-phone.png` });
await checkEntry('dijkstra', '/graph#dijkstra', 'dijkstra(g, from)', 'O((n + m) log m)', 'Paths<V, M.Acc, G.Arc>');
assert.equal(await page.locator('[data-url$="/graph#start-here"]').filter({ hasText: 'dijkstra:' }).count(), 0);
if (process.env.SEARCH_SHOTS) await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/search-phone.png` });
const article = Promise.withResolvers();
await page.route('**/std/graph/**', async (route) => {
  await article.promise;
  await route.continue();
});
await box.press('Enter');
const placeholder = page.getByRole('status').filter({ hasText: 'Loading page' });
await placeholder.waitFor({ timeout: 2000 });
await box.waitFor({ state: 'hidden' });
if (process.env.SEARCH_SHOTS) await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/loading-docs.png` });
article.resolve();
await page.waitForURL(/\/std\/graph\/?#dijkstra$/);
await page.locator('#dijkstra + .reference-entry > p').filter({ hasText: 'dijkstra(g, from)' }).waitFor();
await placeholder.waitFor({ state: 'detached' });
await page.waitForFunction(() => {
  const heading = document.getElementById('dijkstra');
  const rect = heading.getBoundingClientRect();
  return heading.contains(document.elementFromPoint(rect.left + 2, rect.top + rect.height / 2));
});
const graphType = page.locator('#dijkstra + .reference-entry tr')
  .filter({ has: page.locator('td:first-child', { hasText: /^g$/ }) }).locator('td').nth(1);
assert.equal(await graphType.textContent(), 'G: WeightedNext<V, W>');
assert.match(await graphType.getByRole('link', { name: 'WeightedNext' }).getAttribute('href'), /^\/docs\/ref\/std\/graph\/?#weightednext$/);
const signature = page.locator('#dijkstra + .reference-entry > p + figure').first();
assert.equal(await signature.getByRole('region').evaluate((el) => el.scrollWidth > el.clientWidth), false, 'phone signature scrolls sideways');
assert.ok(await signature.evaluate((block) => {
  const button = block.querySelector('button').getBoundingClientRect();
  return Array.from(block.querySelectorAll('.line > span')).every((s) =>
    Array.from(s.getClientRects()).every((r) => r.top >= button.bottom || r.right <= button.left));
}), 'copy button covers signature');
if (process.env.SEARCH_SHOTS) {
  await page.locator('#dijkstra').evaluate((el) => el.scrollIntoView());
  await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/reference-phone.png` });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.locator('#dijkstra').evaluate((el) => el.scrollIntoView());
  await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/reference-desktop.png` });
}
assert.deepEqual(errors, []);
console.log('search-tasks: foreign names, call forms, field and method costs, Enter to reference');
done(0);
