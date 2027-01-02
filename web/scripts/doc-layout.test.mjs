import { expect, it } from 'vitest';
import { mathSpans, plainSpans, texSpans } from './doc-examples.mjs';
import { layoutGaps } from './doc-layout.mjs';

it('checks methods on public owners, even when a private trait also has public methods', () => {
  const method = { kind: 'fn', public: true, name: 'count', summary: 'Number of values.' };
  const owner = { public: true, kind: 'trait', name: 'Counts', summary: 'Counts values.', examples: ['xs.count()'], members: [method] };
  const items = [
    { ...owner, name: 'Private', public: false },
    { ...owner, name: 'Implementation', kind: 'impl' },
    owner,
  ];
  const gaps = layoutGaps({ modules: [{ name: 'ranges', items }] });
  expect([...gaps]).toEqual([['ranges.Counts.count', ['example', 'cost']]]);
});

it('renders the same math as search while preserving literal code in the reference', () => {
  const prose = String.raw`\(\sum n^i\) and \(n\cdot m\)`;
  const code = '`$$inline$$`\n```cp\n$$fenced$$\n```';
  const md = texSpans(prose + ' ' + code);
  expect(mathSpans(md)).toEqual(['\\sum n^i', 'n\\cdot m']);
  expect(plainSpans(md)).toBe('∑ nⁱ and n · m ' + code);
});
