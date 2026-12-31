export const languages = {
  cpp: { name: 'C++', shiki: 'cpp', inventory: 'c-stl' },
  python: { name: 'Python', shiki: 'python', inventory: 'python' },
  java: { name: 'Java', shiki: 'java', inventory: 'java' },
  rust: { name: 'Rust', shiki: 'rust', inventory: 'rust' },
} as const;
export type Lang = keyof typeof languages;

// All language tracks teach the same problems. Switching language keeps the solves.
const lessons = [
  ['1-sum', 'Sum of a list'],
  ['2-pairs', 'Pairs with a target sum'],
  ['3-grid', 'Nearest exit on a grid'],
  ['4-paths', 'Count paths in a DAG'],
  ['5-rmq', 'Range minimum with updates'],
  ['6-multitest', 'Several test cases'],
] as const;

export const quickstartIndex = lessons.map(([id, title]) => ({
  id, title, slug: `quickstart-${id}`,
}));

export type LessonId = typeof quickstartIndex[number]['id'];
