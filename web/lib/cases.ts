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
