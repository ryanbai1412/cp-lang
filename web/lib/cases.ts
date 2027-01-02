import type { Ran } from './cpl';
import type { Multitest } from './multitest';

export type Sample = { input: string; expected?: string };
export const MAX_CASES = 64;

export function parseCases(value: unknown): Sample[] | null {
  if (!Array.isArray(value) || !value.length || value.length > MAX_CASES) return null;
  const cases: Sample[] = [];
  for (const item of value) {
    if (typeof item?.input !== 'string') return null;
    if (item.expected !== undefined && typeof item.expected !== 'string') return null;
    cases.push({ input: item.input, expected: item.expected });
  }
  return cases;
}

export type Difference = { number: number; expected?: string; actual?: string; offset: number };

// Compare decimal values without rounding large contest integers through Number.
function decimal(token: string) {
  if (!/^[+-]?\d+(?:\.\d+)?$/.test(token)) return token;
  const [whole, fraction = ''] = token.replace(/^[+-]?0*/, '').split('.');
  let end = fraction.length;
  while (end && fraction[end - 1] === '0') end--;
  const digits = (whole || '0') + (end ? '.' + fraction.slice(0, end) : '');
  return token.startsWith('-') && digits !== '0' ? '-' + digits : digits;
}

export function firstDifference(expected: string, actual: string): Difference | null {
  const left = expected.matchAll(/\S+/g);
  const right = actual.matchAll(/\S+/g);
  for (let number = 1; ; number++) {
    const a = left.next().value;
    const b = right.next().value;
    if (!a && !b) return null;
    if (a && b && (a[0] === b[0] || decimal(a[0]) === decimal(b[0]))) continue;
    return { number, expected: a?.[0], actual: b?.[0], offset: b?.index ?? actual.length };
  }
}

export type CaseResult = ({ kind: 'output'; batch?: Multitest } & Ran) | { kind: 'error'; message: string };
export type CaseRun = { source: string; input: string; result: CaseResult; ms: number };
type Comparison = 'decimal-tokens' | 'exact-lines';

const lines = (s: string) => s.trimEnd().split('\n').map((line) => line.trimEnd()).join('\n');

// Compare against today's expectation, not the one in effect when the case ran.
export function verdict(policy: Comparison, sample: Sample, source: string, record?: CaseRun) {
  if (!record) return { status: 'Idle' } as const;
  const { result, ms } = record;
  if (record.source !== source || record.input !== sample.input) return { status: 'Stale', result, ms } as const;
  if (result.kind === 'error' || !result.ok) return { status: 'Error', result, ms } as const;
  if (sample.expected === undefined) return { status: 'Done', result, ms } as const;
  if (policy === 'exact-lines') {
    return { status: lines(sample.expected) === lines(result.stdout) ? 'Pass' : 'Fail', result, ms } as const;
  }
  const diff = firstDifference(sample.expected, result.stdout);
  return { status: diff ? 'Fail' : 'Pass', result, ms, diff } as const;
}
