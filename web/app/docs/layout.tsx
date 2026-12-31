import 'katex/dist/katex.min.css';
import { DocsLayout } from 'fumadocs-ui/layouts/notebook';
import type { ReactNode } from 'react';
import { navigationSlots } from '@/components/docs-navigation';
import { notebookOptions } from '@/lib/layout.shared';
import { source } from '@/lib/source';

export default function Layout({ children }: { children: ReactNode }) {
  return (
    <DocsLayout
      tree={source.getPageTree()}
      {...notebookOptions()}
      nav={{ mode: 'top', enabled: false }}
      slots={navigationSlots}
      sidebar={{ prefetch: false }}
    >
      {children}
    </DocsLayout>
  );
}
