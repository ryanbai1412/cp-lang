import { expect, it, vi } from 'vitest';
import { briefCost, callForm } from './doc-brief';
import { searchClient, type Hit } from './search-client';

const url = '/docs/ref/std/seq';
const entry = { name: 'first_ge', call: 'self.first_ge(target)', gives: '?K', cost: 'O(log n)' };
const item = { page_id: '0', url: `${url}#first_ge`, entry };
const docs: Hit[] = [
  { id: '0', page_id: '0', type: 'page', url, content: 'Sequence' },
  { ...item, id: '0-1', type: 'heading', content: '`first_ge`' },
  { ...item, id: '0-2', type: 'text', content: '| Elsewhere | C++ `lower_bound`, Python `bisect_left` |' },
  { id: '0-3', page_id: '0', type: 'heading', url: `${url}#intro`, content: 'Introduction' },
];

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
  expect(rows[0]).toMatchObject({ url: item.url, alias: 'bisect_left', entry });
});

it('keeps commas inside math and indicates omitted clauses', () => {
  expect(briefCost('\\(O(\\min(n,m))\\) amortized; worst case linear')).toBe('\\(O(\\min(n,m))\\) amortized …');
  expect(briefCost('\\(O(n)\\) expected')).toBe('\\(O(n)\\) expected');
  expect(briefCost('constant time, excluding copies')).toBe('constant time …');
});

it('distinguishes method receivers, mutable arguments, defaults, labels and variadic calls', () => {
  const param = { name: 'self', mode: 'mut', default: null, label: null, variadic: false };
  const method = { kind: 'fn', name: 'drain', arguments: [
    param, { ...param, name: 'other' }, { ...param, name: 'limit', mode: '', default: '4' },
    { ...param, name: 'ok', mode: '', label: 'while' },
  ] };
  expect(callForm(method, 'Bag.drain')).toBe('self.drain(mut other, while: ok)');
  expect(callForm({ ...method, arguments: [{ ...param, name: 'xs', variadic: true, mode: '' }] }, 'print'))
    .toBe('print(arg1, arg2, …)');
});
