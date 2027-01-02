import { readFileSync } from 'node:fs';
import type { Metadata } from 'next';
import { Checklist } from './checklist';

export const metadata: Metadata = {
  title: 'Set up CP Lang',
  description: 'Install cpl, connect your editor, and set up the contest loop.',
};

export default function Page() {
  // Only /setup needs network-derived release metadata.
  const preview = process.env.NODE_ENV === 'development' && process.env.CPL_PLAY_PREVIEW === '1';
  const channels = preview ? {} : JSON.parse(readFileSync('generated/downloads.json', 'utf8'));
  return (
    <main className="container mx-auto max-w-3xl px-4 py-12">
      <p className="text-sm text-muted-foreground">Setup · about 10 minutes</p>
      <h1 className="mt-2 text-3xl font-semibold tracking-tight">Set up CP Lang on your machine</h1>
      <p className="mt-2 text-muted-foreground">
        The browser runs the same compiler, but contests go faster in your own editor. Tick each step as you go; this page
        remembers your progress.
      </p>
      <Checklist channels={channels} />
    </main>
  );
}
