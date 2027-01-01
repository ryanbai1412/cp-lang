import { expect, it, vi } from 'vitest';
import { briefCost, callForm } from './doc-brief';
import { searchClient, type Hit } from './search-client';

const url = '/docs/ref/std/seq';
const entry = { name: 'first_ge', aliases: ['lower_bound', 'bisect_left'], call: 'self.first_ge(target)', gives: '?K', cost: 'O(log n)' };
const item = { page_id: '0', url: `${url}#first_ge`, entry };
const docs: Hit[] = [
  { id: '0', page_id: '0', type: 'page', url, content: 'Sequence' },
  { ...item, id: '0-1', type: 'heading', content: '`first_ge`' },
  { id: '0-2', page_id: '0', type: 'heading', url: `${url}#intro`, content: 'Introduction' },
];

it('keeps pasted codes in order, deduplicates them and never autocorrects an unknown code', async () => {
  const client = searchClient(async () => [
    ...docs,
    { type: 'page', content: 'Type mismatch', id: 'E0302', page_id: 'E0302', url: '/errors/E0302' },
    { type: 'page', content: 'Division by zero', id: 'R0203', page_id: 'R0203', url: '/errors/R0203' },
  ]);
  const rows = await client.search('trap: R0203: division by zero\nerror[E0302] see R0203');
  expect(rows.map(h => h.id)).toEqual(['R0203', 'E0302']);
  expect((await client.search('division by zero'))[0].id).toBe('R0203');
  expect(await client.search('E0303')).toEqual([]);
});

it('recognizes membership with different names without intercepting a loop', async () => {
  const client = searchClient(async () => docs);
  expect((await client.search('`vertex not in seen`'))[0].url).toMatch(/#membership$/);
  expect((await client.search('for vertex in seen')).some(r => r.url.endsWith('#membership'))).toBe(false);
});

it('preserves punctuation when searching for a short expression', async () => {
  const client = searchClient(async () => docs);
  for (const [expression, operator] of [
    ['x in 1..=n', 'in'], ['lo..hi', '..'], ['lo ..= hi', '..='],
    ['left & right', '&'], ['x|y', '|'], ['a.contains(i)', '.contains'], ['a is a subset of b', 'subset of'],
    ['a ?? b', '??'], ['cache ??= value', '??='], ['[m]Int', '[n]'], ['x => x + 1', '=>'],
  ]) {
    const results = await client.search(expression);
    expect(results.length).toBeGreaterThan(0);
    expect(results).toEqual(await client.search(operator));
  }
});

it('shares a single load, retries failures, and keeps ordinary headings navigable', async () => {
  const fetch = vi.fn(async () => docs).mockRejectedValueOnce(new Error('offline'));
  const client = searchClient(fetch);
  expect(await client.search(' ')).toEqual([]);
  await expect(client.open()).rejects.toThrow('offline');
  const [named, intro] = await Promise.all([client.search('first_ge'), client.search('Introduction')]);
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(named[0]).toMatchObject({ entry, url: item.url });
  expect(intro.map((h) => h.url)).toEqual([url, `${url}#intro`]);
});

it('returns the canonical entry once with the matched alias, not the first alias', async () => {
  const client = searchClient(async () => docs);
  const rows = await client.search('bisect_left');
  expect(rows).toHaveLength(1);
  expect(rows[0]).toMatchObject({ url: item.url, content: entry.name, alias: 'bisect_left', entry });
});

it('ranks a structured alias above a table that looks like an alias definition', async () => {
  const other = '/docs/guides/other';
  const client = searchClient(async () => [
    { id: '1', page_id: '1', type: 'page', url: other, content: 'Other' },
    { id: '1-1', page_id: '1', type: 'text', url: other, content: '| Elsewhere | `bisect_left` |' },
    { id: '1-2', page_id: '1', type: 'heading', url: other, content: 'Bisect left' },
    ...docs,
  ]);
  expect((await client.search('bisect_left'))[0]).toMatchObject({ url: item.url, alias: 'bisect_left' });
});

it('preserves case when two declarations normalize to the same name', async () => {
  const client = searchClient(async () => [
    docs[0],
    ...['Lift', 'lift'].map((name) => ({ ...docs[1], id: name, entry: { name }, content: name, url: `${url}#${name}` })),
  ]);
  for (const name of ['Lift', 'lift']) expect((await client.search(name))[0].entry?.name).toBe(name);
});

it('prefers a concrete type to a homonymous trait without hiding either or overriding case', async () => {
  const client = searchClient(async () => [
    { id: '1', page_id: '1', type: 'page', url: '/docs/ref/std/rand', content: 'Random' },
    { ...docs[1], id: '1-1', page_id: '1', content: 'Gen', entry: { name: 'Gen', kind: 'trait' } },
    { ...docs[1], id: '1-2', page_id: '1', content: 'gen', entry: { name: 'gen' } },
    docs[0],
    { ...docs[1], content: 'Gen', entry: { name: 'Gen', kind: 'struct' } },
  ]);
  expect((await client.search('Gen')).slice(0, 2).map((h) => h.entry?.kind)).toEqual(['struct', 'trait']);
  expect((await client.search('gen'))[0].entry?.name).toBe('gen');
});

it('does not label a canonical name as its own alias', async () => {
  const map = { name: 'HashMap', aliases: ['HashMap', 'unordered_map'] };
  const client = searchClient(async () => [docs[0], { ...docs[1], entry: map, content: '`HashMap`' }]);
  expect((await client.search('HashMap'))[0].alias).toBeUndefined();
  expect((await client.search('unordered_map'))[0].alias).toBe('unordered_map');
});

it('keeps commas inside math and indicates omitted clauses', () => {
  expect(briefCost('\\(O(\\min(n,m))\\) amortized; worst case linear')).toBe('\\(O(\\min(n,m))\\) amortized …');
  expect(briefCost('\\(O(n)\\) expected')).toBe('\\(O(n)\\) expected');
  expect(briefCost('constant time, excluding copies')).toBe('constant time …');
  expect(briefCost('\\(O(\\min(n,m))\\) amortized; worst case linear', 'completion')).toBe('\\(O(\\min(n,m))\\) amortized');
});

it('distinguishes method receivers, mutable arguments, defaults, labels and variadic calls', () => {
  const param = { name: 'self', mode: 'mut', default: null, label: null, variadic: false };
  const method = { kind: 'fn', name: 'drain', getter: false, arguments: [
    param, { ...param, name: 'other' }, { ...param, name: 'limit', mode: '', default: '4' },
    { ...param, name: 'ok', mode: '', label: 'while' },
  ] };
  expect(callForm(method, 'Bag.drain')).toBe('self.drain(mut other, while: ok)');
  const noArgs = { ...method, arguments: [param] };
  expect(callForm(noArgs, 'Bag.drain')).toBe('self.drain()');
  expect(callForm({ ...noArgs, getter: true, name: 'size' }, 'Bag.size')).toBe('self.size');
  expect(callForm({ ...method, arguments: [], getter: true, name: 'zero' }, 'Mod.zero')).toBe('Mod.zero');
  expect(callForm({ ...method, arguments: [{ ...param, name: 'xs', variadic: true, mode: '' }] }, 'print'))
    .toBe('print(arg1, arg2, …)');
});
