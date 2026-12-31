import type { Metadata } from 'next';
import Link from 'next/link';
import { notFound } from 'next/navigation';
import { Solve } from '@/components/exercise';
import { QuickstartProgress } from '@/components/learn-progress';
import { Button } from '@/components/ui/button';
import { highlight } from '@/lib/highlight';
import { quickstart } from '@/lib/quickstart';
import { type Lang, languages } from '@/lib/quickstart-index';

type Props = { params: Promise<{ lang: string }> };

export function generateStaticParams() {
  return Object.keys(languages).map((lang) => ({ lang }));
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { lang } = await params;
  const l = languages[lang as Lang];
  if (!l) notFound();
  return { title: `CP Lang for ${l.name} programmers`, description: `Six problems, side by side with ${l.name}.` };
}

export default async function Page({ params }: Props) {
  const { lang } = await params;
  if (!(lang in languages)) notFound();
  const l = lang as Lang;
  const problems = quickstart();
  const theirs = await Promise.all(problems.map((p) => highlight(p.yours[l], languages[l].shiki)));
  return (
    <main className="container mx-auto max-w-4xl px-4 py-12">
      <p className="text-sm text-muted-foreground">Quickstart · about 15 minutes</p>
      <h1 className="mt-2 text-3xl font-semibold tracking-tight">CP Lang for {languages[l].name} programmers</h1>
      <p className="mt-2 text-muted-foreground">
        Compare familiar {languages[l].name} patterns with six working CP Lang programs.
        Edit a solution, submit it against the tests, or reset it to the original.
      </p>
      <div className="mt-4 flex flex-wrap gap-2 text-sm">
        {Object.entries(languages).map(([k, v]) => (
          <Button key={k} size="sm" variant={k === l ? 'default' : 'outline'} asChild>
            <Link href={`/learn/from/${k}`} aria-current={k === l ? 'page' : undefined}>{v.name}</Link>
          </Button>
        ))}
        <Button size="sm" variant="link" asChild>
          <Link href={`/docs/ref/lib/inventory#${languages[l].inventory}`}>Look up {languages[l].name} equivalents</Link>
        </Button>
      </div>
      <QuickstartProgress />
      <ol className="mt-12 space-y-16">
        {problems.map((p, i) => (
          <li key={p.id} id={p.id} className="scroll-mt-20">
            <p className="font-mono text-xs text-muted-foreground">
              {i + 1} / {problems.length} · {p.teaches}
            </p>
            <h2 className="mt-1 text-2xl font-semibold tracking-tight">{p.title}</h2>
            <details className="mt-4 rounded-xl border bg-muted/30">
              <summary className="cursor-pointer px-4 py-2 text-sm text-muted-foreground">
                Compare the {languages[l].name} pattern
              </summary>
              <div tabIndex={0}
                className="overflow-x-auto border-t text-xs [&_pre]:!bg-transparent [&_pre]:p-4"
                dangerouslySetInnerHTML={{ __html: theirs[i] }}
              />
            </details>
            <div className="mt-4">
              <p className="mb-4 text-base leading-7">{p.statement}</p>
              <Solve id={p.slug} starter={p.source} tests={p.tests} />
            </div>
            <div className="mt-4 rounded-xl border p-4">
              <p className="text-sm font-medium">What&apos;s different from {languages[l].name}</p>
              <ul className="mt-2 list-disc space-y-1 pl-5 text-sm text-muted-foreground">
                {p.notes[l].map((n) => (
                  <li key={n}>{n.split('`').map((text, i) => i % 2 ? <code key={i}>{text}</code> : text)}</li>
                ))}
              </ul>
            </div>
          </li>
        ))}
      </ol>
      <section className="mt-16 rounded-xl border bg-card p-6">
        <h2 className="text-xl font-semibold">You&apos;ve read six programs</h2>
        <p className="mt-1 text-muted-foreground">Next: problems with verdicts, or look things up.</p>
        <div className="mt-4 flex flex-wrap gap-2">
          <Button asChild>
            <Link href="/learn">Start the course</Link>
          </Button>
          <Button variant="outline" asChild>
            <Link href="/docs/guides/tour">Read the tour</Link>
          </Button>
          <Button variant="outline" asChild>
            <Link href="/setup">Set up your editor</Link>
          </Button>
        </div>
      </section>
    </main>
  );
}
