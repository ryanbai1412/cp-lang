import { Decision, Spec } from '@/components/cite';
import { Card, Cards } from 'fumadocs-ui/components/card';
import defaultMdxComponents from 'fumadocs-ui/mdx';
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/layouts/notebook/page';
import type { Metadata } from 'next';
import { notFound } from 'next/navigation';
import { Install } from '@/components/install';
import { GatedCode } from '@/components/gated-code';
import { Judge } from '@/components/judge';
import { ChapterPractice, LearnProgress, ProgressMark } from '@/components/learn-progress';
import { Runner } from '@/components/runner';
import { learnSource } from '@/lib/source';

type Props = { params: Promise<{ slug?: string[] }> };

export default async function Page({ params }: Props) {
  const { slug } = await params;
  const page = learnSource.getPage(slug);
  if (!page) notFound();
  const MDX = page.data.body;
  const index = !slug?.length || (slug.length === 1 && slug[0] === 'practice');
  const Anchor = defaultMdxComponents.a;
  return (
    <DocsPage toc={page.data.toc} full={page.data.full}>
      <DocsTitle>{page.data.title}</DocsTitle>
      <DocsDescription>{page.data.description}</DocsDescription>
      {index && <LearnProgress />}
      <DocsBody className={index && slug?.length ? 'practice-index' : undefined}>
        <MDX components={{ ...defaultMdxComponents, Card, Cards, Install, GatedCode, Runner, Judge, Decision, Spec,
          a: (props) => (
            <>
              <Anchor {...props} />
              {index && props.href?.startsWith(slug?.length ? '/learn/practice/' : '/learn/read/') &&
                <ProgressMark path={props.href} />}
            </>
          ),
        }} />
      </DocsBody>
      {slug?.[0] === 'read' && <ChapterPractice slug={slug[1]} />}
    </DocsPage>
  );
}

export function generateStaticParams() {
  return learnSource.generateParams();
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { slug } = await params;
  const page = learnSource.getPage(slug);
  if (!page) notFound();
  return { title: page.data.title, description: page.data.description };
}
