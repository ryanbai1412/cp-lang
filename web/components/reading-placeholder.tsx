import { DocsPage } from 'fumadocs-ui/layouts/notebook/page';

export default function ReadingPlaceholder() {
  return (
    <DocsPage breadcrumb={{ enabled: false }} footer={{ enabled: false }} tableOfContent={{ enabled: false }}>
      <div role="status" className="space-y-6">
        <span className="sr-only">Loading page…</span>
        <div aria-hidden="true" className="space-y-4 motion-safe:animate-pulse">
          <div className="h-8 w-3/5 rounded-md bg-muted" />
          <div className="h-5 w-4/5 rounded bg-muted" />
          <div className="mt-10 h-5 w-2/5 rounded bg-muted" />
          <div className="h-4 rounded bg-muted" />
          <div className="h-4 w-5/6 rounded bg-muted" />
          <div className="h-28 rounded-xl bg-muted" />
        </div>
      </div>
    </DocsPage>
  );
}
