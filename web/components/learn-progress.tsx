'use client';

import { ArrowRight, CheckCircle2, Download, Upload } from 'lucide-react';
import Link from 'next/link';
import { useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import course from '@/lib/course.json';
import { decodeProgress, encodeProgress, nextExercise, practiceCount, quickstartProgress, recordSolved, useProgress } from '@/lib/progress';
import { quickstartIndex } from '@/lib/quickstart-index';

const total = course.reduce((n, c) => n + c.exercises.length, 0);
const practice = (id: string) => `/learn/practice/${id}`;

export function ProgressMark({ path }: { path: string }) {
  const { solved } = useProgress();
  const chapter = course.find((c) => path === `/learn/read/${c.slug}`);
  if (chapter) {
    const count = chapter.exercises.filter((p) => solved.has(p.slug)).length;
    return <span className="ms-1.5 whitespace-nowrap text-xs text-muted-foreground">{count}/{chapter.exercises.length} solved</span>;
  }
  if (!solved.has(path.slice('/learn/practice/'.length))) return null;
  return <span className="ms-1.5"><CheckCircle2 className="inline size-4" /><span className="sr-only">Solved</span></span>;
}

export function LearnLink() {
  const { solved } = useProgress();
  const next = nextExercise(solved);
  const started = practiceCount(solved) > 0;
  return (
    <Link href={!started ? '/learn/intro' : next ? practice(next.slug) : '/learn'}>
      {!started ? 'Learn it in 30 minutes' : next ? 'Continue learning' : 'Review the course'} <ArrowRight />
    </Link>
  );
}

function Transfer({ solved }: { solved: ReadonlySet<string> }) {
  const input = useRef<HTMLInputElement>(null);
  const [message, setMessage] = useState('');
  async function merge(file: File) {
    try {
      if (file.size > 64 * 1024) throw new Error('File too large');
      const ids = decodeProgress(await file.text());
      recordSolved(ids);
      setMessage('Progress merged. Existing solves and drafts are unchanged.');
    } catch {
      setMessage('Not a valid CP Lang progress file. Nothing changed.');
    }
  }
  return (
    <>
      <Button asChild variant="ghost" size="sm">
        <a href={`data:application/json;charset=utf-8,${encodeURIComponent(encodeProgress(solved))}`}
          download="cp-lang-progress.json" title="Download solved problem IDs, without code">
          <Download /> Export
        </a>
      </Button>
      <Button variant="ghost" size="sm" onClick={() => input.current?.click()} title="Merge solves from another browser">
        <Upload /> Import
      </Button>
      <input hidden ref={input} type="file" accept=".json,application/json" aria-label="Progress file"
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = '';
          if (file) void merge(file);
        }} />
      {message && <span role="status" className="basis-full text-sm">{message}</span>}
    </>
  );
}

export function QuickstartProgress() {
  const { solved, temporary } = useProgress();
  const { count, next } = quickstartProgress(solved);
  return (
    <section aria-label="Quickstart progress" className="mt-6 space-y-2 rounded-xl border bg-card p-4 text-sm">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-medium">{count} of {quickstartIndex.length} programs passed</span>
        <Button size="sm" asChild className="h-auto whitespace-normal py-2">
          {next ? <a href={`#${next.id}`}>{count ? 'Continue' : 'Start'}: {next.title} <ArrowRight /></a>
            : <Link href="/learn/practice">Try a practice problem <ArrowRight /></Link>}
        </Button>
      </div>
      <p className="text-muted-foreground">
        {temporary ? 'Storage unavailable. Export from Learn before leaving.' : 'Progress is shared across languages in this browser. Each language keeps its own drafts.'}
      </p>
    </section>
  );
}

export function LearnProgress() {
  const { solved, temporary } = useProgress();
  const next = nextExercise(solved);
  const count = practiceCount(solved);
  return (
    <section aria-label="Practice progress" className="mb-6 space-y-3 rounded-xl border bg-card p-4 text-sm">
      <div className="flex flex-wrap items-center gap-1">
        <span className="me-auto basis-full font-medium sm:basis-auto">{count} of {total} problems solved</span>
        <Transfer solved={solved} />
      </div>
      <progress aria-label="Solved problems" className="block h-1.5 w-full overflow-hidden rounded-full accent-primary [&::-webkit-progress-bar]:bg-muted [&::-webkit-progress-value]:bg-primary"
        value={count} max={total} />
      <div className="flex flex-wrap items-center justify-between gap-3">
        <span className="text-muted-foreground">
          {temporary ? 'Storage unavailable. Export before leaving to keep your progress.' : 'Saved in this browser. Exports include practice and quickstart progress, not code.'}
        </span>
        {next ? (
          <Button asChild size="sm" className="h-auto whitespace-normal py-2">
            <Link href={practice(next.slug)}>{count ? 'Continue' : 'Try'}: {next.title} <ArrowRight /></Link>
          </Button>
        ) : <span className="flex items-center gap-2"><CheckCircle2 className="size-4" /> All problems solved</span>}
      </div>
    </section>
  );
}

export function ChapterPractice({ slug }: { slug: string }) {
  const { solved } = useProgress();
  const chapter = course.find((c) => c.slug === slug);
  if (!chapter) return null;
  const count = chapter.exercises.filter((p) => solved.has(p.slug)).length;
  return (
    <section aria-label="Chapter practice" className="mt-6 space-y-3 rounded-xl border bg-card p-4 text-sm">
      <div className="font-medium">Practice · {count} of {chapter.exercises.length} solved</div>
      <div className="flex flex-wrap gap-2">
        {chapter.exercises.map((p) => (
          <Button key={p.slug} variant="outline" size="sm" asChild className="h-auto whitespace-normal py-2">
            <Link href={practice(p.slug)}>
              {solved.has(p.slug) && <><CheckCircle2 /><span className="sr-only">Solved: </span></>}{p.title}
            </Link>
          </Button>
        ))}
      </div>
    </section>
  );
}

export function AfterSolve({ id }: { id: string }) {
  const { solved, temporary } = useProgress();
  const chapter = course.find((c) => c.exercises.some((p) => p.slug === id));
  const next = chapter ? nextExercise(solved, chapter.slug) : quickstartProgress(solved).next;
  return (
    <div className="space-y-1 text-sm">
      {temporary && <p role="status">Storage unavailable. This solve will be lost on reload.</p>}
      <Link className="underline underline-offset-4" href={next ? ('id' in next ? `#${next.id}` : practice(next.slug)) : '/learn'}>
        {next ? `Next problem: ${next.title}` : `${chapter ? 'Chapter' : 'Quickstart'} complete · View course progress`}
      </Link>
    </div>
  );
}
