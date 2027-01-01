import { readFileSync } from 'node:fs';
import type { Metadata } from 'next';
import { heroPrograms, libraryPrograms, playgroundPrograms } from '@/lib/landing';
import { Playground } from './playground';

export const metadata: Metadata = {
  title: 'Playground',
  description: 'Write and run CP Lang in your browser.',
};

export default async function Page() {
  const groups = await Promise.all([heroPrograms(), playgroundPrograms(), libraryPrograms()]);
  const live = groups.flat().filter((e) => e.status === 'runs');
  const examples = live.map(({ id, title, source, stdin }) => ({ id, title, source, stdin }));
  const generator = readFileSync('content/stress/generator.cp', 'utf8');
  const [helper, body] = generator.split('\n// Generator body\n');
  if (!helper || !body) throw new Error('Missing stress generator helper or example');
  return <Playground examples={examples} generator={{ helper, body }} />;
}
