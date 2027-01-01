import { expect, it } from 'vitest';
import type { TraceEvent } from './cpl';
import { describeEvent, history } from './history';

function event(frame: number, kind: TraceEvent['kind'], value: string, binding?: string): TraceEvent {
  const start = { line: 1, character: 4 };
  return {
    kind, binding, func: 'recur', frame, depth: frame, name: 'x',
    values: [value], range: { start, end: start },
  };
}

it('keeps recursive calls, shadows and writes to the same global distinct at one line', () => {
  const { visits, lines, bindings } = history([
    event(0, 'write', '1', 'g:1'),
    event(1, 'enter', '3'),
    event(1, 'bind', '3', 'l:1'),
    event(2, 'enter', '2'),
    event(2, 'bind', '2', 'l:1'),
    event(2, 'bind', '5', 'l:2'),
    event(2, 'write', '4', 'g:1'),
    event(2, 'exit', '2'),
    event(1, 'bind', '3', 'l:1'),
  ]);
  expect(bindings.size).toBe(4);
  expect(lines.get(2)).toEqual(visits);
  expect(visits[4].previous).toBeUndefined();
  expect(visits[5].previous).toBeUndefined();
  expect(describeEvent(visits[6])).toBe('x = 1 → 4');
  expect(visits[6].call).toMatchObject({ entry: 3, exit: 7, parent: { entry: 1 } });
  expect(visits[8].call?.exit).toBeUndefined();
  expect(describeEvent(visits[8])).toBe('x = 3 → 3');
});
