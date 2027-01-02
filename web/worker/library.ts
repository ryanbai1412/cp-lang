import {
  generateAuthenticationOptions, generateRegistrationOptions, verifyAuthenticationResponse,
  verifyRegistrationResponse, type AuthenticationResponseJSON, type RegistrationResponseJSON,
} from '@simplewebauthn/server';
import { readBackup } from '../lib/workspace.ts';

interface ObjectData {
  etag: string;
  text(): Promise<string>;
}
export interface PrivateBucket {
  get(key: string): Promise<ObjectData | null>;
  put(key: string, data: string, options?: { onlyIf: { etagMatches?: string; etagDoesNotMatch?: string } }): Promise<{ etag: string } | null>;
  delete(key: string): Promise<void>;
}

const ttl = 30 * 86400;
const token = () => crypto.randomUUID();
const cookie = (name: string, value: string, seconds: number) =>
  '__Host-cpl-' + name + '=' + value + '; Path=/; Max-Age=' + seconds + '; Secure; HttpOnly; SameSite=Strict';
const json = (data: unknown, status = 200, headers?: Record<string, string>) =>
  Response.json(data, { status, headers: { 'Cache-Control': 'private, no-store', ...headers } });
const fail = (status: number) => json({ error: status }, status);
const createOnly = { onlyIf: { etagDoesNotMatch: '*' } };

async function boundedBody(request: Request, limit: number) {
  if (Number(request.headers.get('content-length')) > limit) return null;
  const reader = request.body?.getReader();
  if (!reader) return '';
  const decoder = new TextDecoder();
  let body = '';
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return body + decoder.decode();
    limit -= value.length;
    if (limit < 0) {
      await reader.cancel();
      return null;
    }
    body += decoder.decode(value, { stream: true });
  }
}

export async function library(request: Request, bucket: PrivateBucket) {
  const url = new URL(request.url);
  const route = url.pathname.slice('/api/library/'.length).replace(/\/$/, '');
  if (!request.headers.has('X-Workspace') || (request.method !== 'GET' && request.headers.get('Origin') !== url.origin))
    return fail(403);

  const prefix = 'private/' + url.host + '/';
  const cookies = request.headers.get('cookie') ?? '';
  const session = /(?:^|;\s*)__Host-cpl-session=([0-9a-f-]{36})(?:;|$)/.exec(cookies)?.[1];
  const sessionKey = prefix + 'sessions/' + session;
  if (route === 'logout' && request.method === 'POST') {
    if (session) await bucket.delete(sessionKey);
    return json({}, 200, { 'Set-Cookie': cookie('session', '', 0) });
  }
  if (route === 'data') {
    const stored = session && await bucket.get(sessionKey);
    if (!stored) return fail(401);
    const { account, expires } = JSON.parse(await stored.text());
    if (expires <= Date.now() || account !== request.headers.get('X-Workspace')) return fail(401);
    const key = prefix + 'workspaces/' + account;
    if (request.method === 'GET') {
      const object = await bucket.get(key);
      if (!object) return json({ version: 1, entries: [] });
      const headers = { ETag: '"' + object.etag + '"', 'Cache-Control': 'private, no-store', 'Content-Type': 'application/json' };
      if (headers.ETag === request.headers.get('If-None-Match')) return new Response(null, { status: 304, headers });
      return new Response(await object.text(), { headers });
    }
    if (request.method !== 'PUT') return fail(405);
    const tag = request.headers.get('If-Match');
    if (!tag || !/^(?:\*|"[a-z0-9-]+")$/i.test(tag)) return fail(428);
    const body = await boundedBody(request, 16 * 1024 * 1024);
    if (body === null) return fail(413);
    try { readBackup(body); } catch { return fail(400); }
    const result = await bucket.put(key, body, tag === '*' ? createOnly : { onlyIf: { etagMatches: tag.slice(1, -1) } });
    return result ? json({}, 200, { ETag: '"' + result.etag + '"' }) : fail(412);
  }

  if (request.method !== 'POST') return fail(405);
  if (route === 'register' || route === 'login') {
    const account = token();
    const options = route === 'register' ? await generateRegistrationOptions({
      rpName: 'CP Lang', rpID: url.hostname, userName: 'CP Lang · ' + account.slice(0, 8),
      userID: new TextEncoder().encode(account),
      authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
    }) : await generateAuthenticationOptions({ rpID: url.hostname, userVerification: 'required' });
    const id = token();
    await bucket.put(prefix + 'challenges/' + id, JSON.stringify({
      account, route, challenge: options.challenge, expires: Date.now() + 300000,
    }));
    return json(options, 200, { 'Set-Cookie': cookie('challenge', id, 300) });
  }
  if (route !== 'verify') return fail(404);
  const id = /(?:^|;\s*)__Host-cpl-challenge=([0-9a-f-]{36})(?:;|$)/.exec(cookies)?.[1];
  if (!id) return fail(401);
  const key = prefix + 'challenges/' + id;
  const challenge = await bucket.get(key);
  if (!challenge) return fail(401);
  const pending = JSON.parse(await challenge.text());
  if (pending.expires <= Date.now() || !pending.challenge) return fail(401);
  // Consume atomically before verification, including for zero-counter synced passkeys.
  if (!await bucket.put(key, '{}', { onlyIf: { etagMatches: challenge.etag } })) return fail(401);
  await bucket.delete(key);
  const text = await boundedBody(request, 65536);
  if (!text) return fail(400);
  const expectations = { expectedOrigin: url.origin, expectedRPID: url.hostname, expectedChallenge: pending.challenge };
  let account: string;
  try {
    const response = JSON.parse(text);
    if (typeof response.id !== 'string' || !/^[A-Za-z0-9_-]{1,900}$/.test(response.id)) return fail(400);
    const credentialKey = prefix + 'credentials/' + response.id;
    if (pending.route === 'register') {
      const result = await verifyRegistrationResponse({ ...expectations, response: response as RegistrationResponseJSON });
      if (!result.verified || result.registrationInfo.credential.id !== response.id) return fail(401);
      account = pending.account;
      const { publicKey, counter } = result.registrationInfo.credential;
      if (!await bucket.put(credentialKey, JSON.stringify({ account, publicKey: Array.from(publicKey), counter }), createOnly))
        return fail(409);
    } else {
      const record = await bucket.get(credentialKey);
      if (!record) return fail(401);
      const credential = JSON.parse(await record.text());
      const result = await verifyAuthenticationResponse({
        ...expectations, response: response as AuthenticationResponseJSON,
        credential: { id: response.id, publicKey: Uint8Array.from(credential.publicKey), counter: credential.counter },
      });
      if (!result.verified) return fail(401);
      account = credential.account;
      const counter = result.authenticationInfo.newCounter;
      if (counter && !await bucket.put(credentialKey, JSON.stringify({ ...credential, counter }), { onlyIf: { etagMatches: record.etag } }))
        return fail(401);
    }
  } catch { return fail(401); }
  const next = token();
  await bucket.put(prefix + 'sessions/' + next, JSON.stringify({ account, expires: Date.now() + ttl * 1000 }));
  return json({ account }, 200, { 'Set-Cookie': cookie('session', next, ttl) });
}
