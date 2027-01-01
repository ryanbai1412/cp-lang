import { expect, it } from 'vitest';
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
