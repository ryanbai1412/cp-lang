import type { Metadata } from 'next';
import { heroPrograms, libraryPrograms } from '@/lib/landing';
import { Playground } from './playground';

export const metadata: Metadata = {
  title: 'Playground',
  description: 'Write and run CP Lang in your browser.',
};

export default async function Page() {
  const live = (await Promise.all([heroPrograms(), libraryPrograms()])).flat().filter((e) => e.status === 'runs');
  const examples = live.map(({ id, title, source, stdin }) => ({ id, title, source, stdin }));
  return <Playground examples={examples} />;
}
