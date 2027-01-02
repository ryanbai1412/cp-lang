import { Card, Cards } from 'fumadocs-ui/components/card';
import type { AsyncDocCollectionEntry, DocCollectionEntry } from 'fumadocs-mdx/runtime/server';
import defaultMdxComponents from 'fumadocs-ui/mdx';
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/layouts/notebook/page';
import type { Metadata } from 'next';
import { notFound } from 'next/navigation';
import { Install } from '@/components/install';
import { GatedCode } from '@/components/gated-code';
import { ReadingAnchor } from '@/components/reading-anchor';
import { Runner } from '@/components/runner';
import { source } from '@/lib/source';

type Props = { params: Promise<{ slug?: string[] }> };

function content(data: AsyncDocCollectionEntry | DocCollectionEntry) {
  return 'load' in data ? data.load() : data;
}

function StaticLibraryBlock({ html }: { html: string }) {
  return <div dangerouslySetInnerHTML={{ __html: html }} />;
}

export default async function Page({ params }: Props) {
  const { slug } = await params;
  const page = source.getPage(slug);
  if (!page) notFound();
  const { body: MDX, toc } = await content(page.data);
  return (
    <DocsPage toc={toc} full={page.data.full}>
      <DocsTitle>{page.data.title}</DocsTitle>
      <DocsDescription>{page.data.description}</DocsDescription>
      <DocsBody className={page.url.startsWith('/docs/ref/std/') ? 'std-reference' : undefined}>
        <MDX components={{ ...defaultMdxComponents, Card, Cards, Install, GatedCode, Runner, StaticLibraryBlock }} />
        <ReadingAnchor />
      </DocsBody>
    </DocsPage>
  );
}

export function generateStaticParams() {
  return source.generateParams();
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { slug } = await params;
  const page = source.getPage(slug);
  if (!page) notFound();
  return { title: page.data.title, description: page.data.description };
}
