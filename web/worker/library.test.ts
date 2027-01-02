import { describe, expect, it } from 'vitest';
import { library, type PrivateBucket } from './library';
import { backup, solution } from '../lib/workspace';

function fixture() {
  const account = crypto.randomUUID();
  const session = crypto.randomUUID();
  const objects = new Map<string, { etag: string; text(): Promise<string> }>();
  const bucket: PrivateBucket = {
    async get(key) { return objects.get(key) ?? null; },
    async put(key, value, options) {
      const current = objects.get(key);
      if (options?.onlyIf.etagDoesNotMatch === '*' && current) return null;
      if (options?.onlyIf.etagMatches && current?.etag !== options.onlyIf.etagMatches) return null;
      const object = { etag: crypto.randomUUID(), text: async () => value };
      objects.set(key, object);
      return object;
    },
    async delete(key) { objects.delete(key); },
  };
  const authorize = (expires: number) => bucket.put('private/example.org/sessions/' + session, JSON.stringify({ account, expires }));
  const send = (method = 'GET', body?: string, etag = '*', headers = {}, route = 'data') =>
    library(new Request('https://example.org/api/library/' + route + '/', {
      method, body, headers: {
        Origin: 'https://example.org', Cookie: '__Host-cpl-session=' + session, 'X-Workspace': account, 'If-Match': etag, ...headers,
      },
    }), bucket);
  return { authorize, send };
}

describe('private workspace', () => {
  it('checks the session, account, origin, expiry and logout', async () => {
    const { authorize, send } = fixture();
    expect((await send()).status).toBe(401);
    await authorize(Date.now() - 100);
    expect((await send()).status).toBe(401);
    await authorize(Date.now() + 60000);
    expect((await send('GET', undefined, '*', { 'X-Workspace': 'another' })).status).toBe(401);
    expect((await send('PUT', backup({}), '*', { Origin: 'https://example.com' })).status).toBe(403);
    expect((await send('POST', '', '*', {}, 'logout')).status).toBe(200);
    expect((await send()).status).toBe(401);
  });

  it('accepts one writer per revision and rejects broken snapshots', async () => {
    const { authorize, send } = fixture();
    await authorize(Date.now() + 60000);
    const a = backup({ a: solution('a.cp') });
    const b = backup({ b: solution('b.cp') });
    const first = await send('PUT', a);
    expect(first.status).toBe(200);
    expect((await send('PUT', b)).status).toBe(412);
    const tag = first.headers.get('etag')!;
    expect((await send('PUT', '{}', tag)).status).toBe(400);
    expect((await send('GET', undefined, '*', { 'If-None-Match': tag })).status).toBe(304);
    expect((await send('PUT', b, tag)).status).toBe(200);
    expect((await send('PUT', a, tag)).status).toBe(412);
    expect(await (await send()).text()).toBe(b);
  });

  it('binds a passkey challenge to the browser and consumes it once', async () => {
    const { send } = fixture();
    const result = await send('POST', '', '*', {}, 'register');
    expect((await result.json()).authenticatorSelection.residentKey).toBe('required');
    const Cookie = result.headers.get('set-cookie')!.split(';')[0];
    expect((await send('POST', '{}', '*', { Cookie }, 'verify')).status).toBe(400);
    expect((await send('POST', '{}', '*', { Cookie }, 'verify')).status).toBe(401);
  });
});
