import { readFileSync } from 'node:fs';
import type { Metadata } from 'next';
import { Playground } from './playground';

export const metadata: Metadata = {
  title: 'Playground',
  description: 'Write and run CP Lang in your browser.',
};

export default async function Page() {
  if (process.env.NODE_ENV === 'development' && process.env.CPL_PLAY_PREVIEW === '1') {
    const { headers } = await import('next/headers');
    const path = (await headers()).has('x-play-probe') ? '/probe' : '/wasm/status.json';
    const response = await fetch(`${process.env.CPL_PLAY_ORIGIN}${path}`, { cache: 'no-store' });
    const preview = await response.json();
    return <Playground examples={preview.examples} generator={preview.generator} preview={preview} />;
  }
  const { heroPrograms, libraryPrograms, playgroundPrograms } = await import('@/lib/landing');
  const groups = await Promise.all([heroPrograms(), playgroundPrograms(), libraryPrograms()]);
  const live = groups.flat().filter((e) => e.status === 'runs');
  const examples = live.map(({ id, title, source, stdin }) => ({ id, title, source, stdin }));
  const generator = readFileSync('content/stress/generator.cp', 'utf8');
  const [helper, body] = generator.split('\n// Generator body\n');
  if (!helper || !body) throw new Error('Missing stress generator helper or example');
  return <Playground examples={examples} generator={{ helper, body }} />;
}
