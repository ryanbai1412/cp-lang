import { decodeShare, encodeShare, parseSnapshot } from '../lib/share';
import { describe, expect, it } from 'vitest';
import worker from './index';
import { type Bucket, create, MAX_BYTES, read } from './share';

function memory(): Bucket & { size(): number } {
  const store = new Map<string, string>();
  return {
    async get(k) {
      const v = store.get(k);
      return v === undefined ? null : { text: async () => v };
    },
    async head(k) {
      return store.has(k) ? {} : null;
    },
    async put(k, v) {
      store.set(k, v);
      return {};
    },
    size: () => store.size,
  };
}

const post = (body: string) => new Request('https://example.com/api/share', { method: 'POST', body });

describe('report links', () => {
  function service(allowed = true) {
    const bucket = memory();
    const fetch = (path: string, init?: RequestInit) => worker.fetch(new Request(`https://example.com${path}`, init), {
      SHARES: bucket,
      SHARE_LIMIT: { async limit() { return { success: allowed }; } },
      ASSETS: { async fetch() { throw new Error('expected a Worker route'); } },
    });
    const publish = (text: unknown) => fetch('/api/report', { method: 'POST', body: JSON.stringify(text) });
    return { bucket, fetch, publish };
  }

  it('serves exactly the edited text, never HTML or a runnable program', async () => {
    const { bucket, fetch, publish } = service();
    const text = 'Wrong row → 2\n\n<script>alert(1)</script>\n';
    const result = await publish(text);
    expect(result.status).toBe(201);
    const { url, id } = await result.json();
    expect(url).toMatch(/^\/r\/[0-9A-Za-z]{10}$/);
    expect((await (await publish(text)).json()).url).toBe(url);
    expect(bucket.size()).toBe(1);
    const report = await fetch(url);
    expect(report.headers.get('Content-Type')).toBe('text/plain; charset=utf-8');
    expect(report.headers.get('X-Content-Type-Options')).toBe('nosniff');
    expect(report.headers.get('X-Robots-Tag')).toContain('noindex');
    expect(await report.text()).toBe(text);
    expect((await fetch(`/p/${id}`)).status).toBe(404);
    expect((await fetch(`/api/p/${id}`)).status).toBe(404);
    const program = await (await create(post('{"src":"print(1)","version":"test"}'), bucket)).json();
    expect((await fetch(`/r/${program.id}`)).status).toBe(404);
  });

  it('rejects empty, invalid, oversized and rate-limited reports without storing them', async () => {
    const { bucket, publish } = service();
    for (const invalid of [null, {}, '  ']) expect((await publish(invalid)).status).toBe(400);
    expect((await publish('é'.repeat(MAX_BYTES / 2))).status).toBe(413);
    expect(bucket.size()).toBe(0);
    const limited = service(false);
    expect((await limited.publish('report')).status).toBe(429);
    expect(limited.bucket.size()).toBe(0);
  });
});

describe('share links', () => {
  it('round-trips all cases, including checked empty output, and rejects broken cases', async () => {
    const bucket = memory();
    const cases = [{ input: '3', expected: '6' }, { input: '0', expected: '' }, { input: '2' }];
    const data = { src: 'print(6)', cases, version: 'test' };
    const { id } = await (await create(post(JSON.stringify(data)), bucket)).json();
    expect(await read(id, bucket)).toEqual({ ...data, in: '3', v: 1 });
    expect((await create(post(JSON.stringify({ ...data, cases: [null] })), bucket)).status).toBe(400);
  });

  it('stores a snapshot under a stable 10-character id and reads it back', async () => {
    const bucket = memory();
    const body = JSON.stringify({ src: 'print(1)\n', in: '', version: '0.2.2' });
    const first = await (await create(post(body), bucket)).json();
    const second = await (await create(post(body), bucket)).json();
    expect(first.id).toMatch(/^[0-9A-Za-z]{10}$/);
    expect(second.id).toBe(first.id);
    expect(bucket.size()).toBe(1);
    expect(await read(first.id, bucket)).toEqual({ v: 1, src: 'print(1)\n', in: '', version: '0.2.2' });
  });

  it('rejects oversized, malformed and unknown snapshots', async () => {
    const bucket = memory();
    const big = JSON.stringify({ src: 'x'.repeat(MAX_BYTES), in: '', version: '0.2.2' });
    expect((await create(post(big), bucket)).status).toBe(413);
    expect((await create(post('nope'), bucket)).status).toBe(400);
    expect((await create(post('{"src":1}'), bucket)).status).toBe(400);
    expect(await read('../etc', bucket)).toBeNull();
    expect(await read('AAAAAAAAAA', bucket)).toBeNull();
  });
});

describe('playground share formats', () => {
  it('reads legacy fragments and round-trips Unicode and multiple cases', () => {
    expect(decodeShare('#c=eyJzcmMiOiJ4In0')).toEqual({ src: 'x', in: '' });
    const cases = [{ input: 'λ', expected: 'π' }, { input: '2' }];
    const program = { src: 'print("λ")', in: 'legacy', cases };
    expect(decodeShare('#' + encodeShare(program.src, program.in, cases))).toEqual(program);
    expect(parseSnapshot({ ...program, version: 'dev' })).toEqual({ ...program, v: 1, version: 'dev', in: 'λ' });
  });

  it('rejects malformed cases in both formats and requires a version for stored snapshots', () => {
    const invalid = { src: 'x', cases: [{ input: 1 }], version: 'dev' };
    expect(decodeShare('#c=' + btoa(JSON.stringify(invalid)))).toBeNull();
    expect(parseSnapshot(invalid)).toBeNull();
    expect(parseSnapshot({ src: 'x' })).toBeNull();
  });
});
