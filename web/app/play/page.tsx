import { playgroundExamples, readProgram } from '@/lib/play-examples';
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
    return <Playground examples={preview.examples} preview={preview} />;
  }
  const { gate } = await import('@/lib/gate');
  const web = process.cwd();
  const examples = playgroundExamples((file) => gate[file].status === 'runs' ? readProgram(web, file) : null);
  return <Playground examples={examples} />;
}
