import { parseCases, type Sample } from '../lib/cases';

export interface Bucket {
  get(key: string): Promise<{ text(): Promise<string> } | null>;
  head(key: string): Promise<unknown | null>;
  put(key: string, value: string, options?: { httpMetadata?: { contentType?: string } }): Promise<unknown>;
}

export interface Snapshot {
  v: 1;
  src: string;
  in: string;
  cases?: Sample[];
  version: string;
}

export const MAX_BYTES = 64 * 1024;
const alphabet = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz';
export const hashPattern = /^[0-9A-Za-z]{10}$/;

export async function shareId(body: string): Promise<string> {
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(body)));
  let n = 0n;
  for (const b of digest.slice(0, 8)) n = (n << 8n) | BigInt(b);
  let id = '';
  for (let i = 0; i < 10; i++) {
    id = alphabet[Number(n % 62n)] + id;
    n /= 62n;
  }
  return id;
}

export function parseSnapshot(raw: unknown): Snapshot | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const r = raw as Record<string, unknown>;
  if (typeof r.src !== 'string' || typeof (r.in ?? '') !== 'string' || typeof r.version !== 'string') return null;
  const cases = r.cases === undefined ? undefined : parseCases(r.cases);
  if (cases === null) return null;
  return { v: 1, src: r.src, in: cases?.[0].input ?? (r.in as string | undefined) ?? '', cases, version: r.version };
}

const json = (data: unknown, status = 200) =>
  new Response(JSON.stringify(data), { status, headers: { 'Content-Type': 'application/json' } });

const reportType = 'text/plain; charset=utf-8';

export async function create(request: Request, bucket: Bucket, kind: 'program' | 'report' = 'program'): Promise<Response> {
  const text = await request.text();
  if (new TextEncoder().encode(text).length > MAX_BYTES) return json({ error: `${kind} is over 64 KB` }, 413);
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return json({ error: 'body is not JSON' }, 400);
  }
  let body: string;
  if (kind === 'report') {
    if (typeof raw !== 'string' || !raw.trim()) return json({ error: 'expected nonempty report text' }, 400);
    body = raw;
  } else {
    const snapshot = parseSnapshot(raw);
    if (!snapshot) return json({ error: 'expected {src, in, version}' }, 400);
    body = JSON.stringify(snapshot);
  }
  const id = await shareId(body);
  const key = kind === 'report' ? `reports/${id}` : id;
  const contentType = kind === 'report' ? reportType : 'application/json';
  if (!(await bucket.head(key))) await bucket.put(key, body, { httpMetadata: { contentType } });
  return json({ id, url: kind === 'report' ? `/r/${id}` : `/p/${id}` }, 201);
}

export async function readReport(id: string, bucket: Bucket): Promise<Response> {
  const report = hashPattern.test(id) && await bucket.get(`reports/${id}`);
  if (!report) return new Response('Report not found.', { status: 404 });
  return new Response(await report.text(), {
    headers: {
      'Content-Type': reportType,
      'X-Content-Type-Options': 'nosniff',
      'Content-Security-Policy': "default-src 'none'; frame-ancestors 'none'",
      'X-Robots-Tag': 'noindex, nofollow',
      'Cache-Control': 'no-store',
    },
  });
}

export async function read(id: string, bucket: Bucket): Promise<Snapshot | null> {
  if (!hashPattern.test(id)) return null;
  const object = await bucket.get(id);
  return object ? parseSnapshot(JSON.parse(await object.text())) : null;
}
