import { expect, it } from 'vitest';
import course from './course.json';
import { pages } from '../content/learn/practice/meta.json';
import { pages as chapters } from '../content/learn/read/meta.json';
import { decodeProgress, encodeProgress, nextExercise, practiceCount, quickstartProgress } from './progress';
import { quickstart } from './quickstart';

it('shares quickstart solves across languages without counting them as graded practice', () => {
  const lessons = quickstart();
  const solved = new Set(['late-bus']);
  for (const [i, lesson] of lessons.entries()) {
    expect(quickstartProgress(solved)).toEqual({ count: i, next: expect.objectContaining({ slug: lesson.slug }) });
    solved.add(lesson.slug);
  }
  const restored = new Set(decodeProgress(encodeProgress(solved)));
  expect(quickstartProgress(restored)).toEqual({ count: lessons.length, next: undefined });
  expect(practiceCount(restored)).toBe(1);
  expect(nextExercise(restored)?.slug).toBe(pages[0]);
});

it('covers the sidebar in order and continues at the first gap, even across chapter boundaries', () => {
  expect(course.map((c) => c.slug)).toEqual(chapters);
  expect(course.every((c) => c.exercises.length >= 2)).toBe(true);
  expect(course.flatMap((c) => c.exercises.map((p) => p.slug))).toEqual(pages);
  const solved = new Set(pages);
  expect(nextExercise(solved)).toBeUndefined();
  for (const id of pages.toReversed()) {
    solved.delete(id);
    expect(nextExercise(solved)?.slug).toBe(id);
    expect(new Set(decodeProgress(encodeProgress(solved)))).toEqual(solved);
  }
  solved.add('second-place');
  expect(nextExercise(solved, 'optionals')?.slug).toBe('late-bus');
  solved.add('late-bus');
  expect(nextExercise(solved, 'optionals')).toBeUndefined();
});

it('rejects the whole file on unknown IDs, malformed values or unsupported versions', () => {
  for (const raw of ['{', 'null', '{}', '{"version":2,"solved":[]}', '{"version":1,"solved":"odd-one-out"}',
    '{"version":1,"solved":["odd-one-out",0]}', '{"version":1,"solved":["odd-one-out","__proto__"]}']) {
    expect(() => decodeProgress(raw)).toThrow();
  }
  expect(decodeProgress('{"version":1,"solved":["late-bus","late-bus"]}')).toEqual(['late-bus']);
});
