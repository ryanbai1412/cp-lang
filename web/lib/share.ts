import { parseCases, type Sample } from './cases';

export const hashPattern = /^[0-9A-Za-z]{10}$/;

export interface Program {
  src: string;
  in: string;
  cases?: Sample[];
}

export interface Snapshot extends Program {
  v: 1;
  version: string;
}

function parseProgram(raw: unknown): Program | null {
  if (!raw || typeof raw !== 'object') return null;
  const { src, in: stdin, cases: samples } = raw as Record<string, unknown>;
  const input = stdin ?? '';
  if (typeof src !== 'string' || typeof input !== 'string') return null;
  const cases = samples === undefined ? undefined : parseCases(samples);
  return cases === null ? null : { src, in: input, cases };
}

export function parseSnapshot(raw: unknown): Snapshot | null {
  if (!raw || typeof raw !== 'object' || !('version' in raw) || typeof raw.version !== 'string') return null;
  const program = parseProgram(raw);
  if (!program) return null;
  // The Worker hashes this JSON, so preserve the field order of existing links.
  const { src, in: stdin, cases } = program;
  return { v: 1, src, in: cases?.[0].input ?? stdin, cases, version: raw.version };
}

export function encodeShare(source: string, stdin: string, cases?: Sample[]): string {
  const bytes = new TextEncoder().encode(JSON.stringify({ v: 1, src: source, in: stdin, cases }));
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return `c=${btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')}`;
}

export function decodeShare(hash: string): Program | null {
  const match = /(?:^#?|&)c=([^&]+)/.exec(hash);
  if (!match) return null;
  try {
    const bin = atob(match[1].replace(/-/g, '+').replace(/_/g, '/'));
    const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
    return parseProgram(JSON.parse(new TextDecoder().decode(bytes)));
  } catch {
    return null;
  }
}
