'use client';
import { useDocsSearch } from 'fumadocs-core/search/client';
import {
  SearchDialog,
  SearchDialogClose,
  SearchDialogContent,
  SearchDialogHeader,
  SearchDialogIcon,
  SearchDialogInput,
  SearchDialogList,
  SearchDialogListItem,
  SearchDialogOverlay,
  useSearch,
  type SearchItemType,
} from 'fumadocs-ui/components/dialog/search';
import type { SharedProps } from 'fumadocs-ui/contexts/search';
import { useEffect, type MouseEvent } from 'react';
import type { Entry, Result } from '@/lib/search-client';

function LibraryRow({ entry, alias, url }: { entry: Entry; alias?: string; url: string }) {
  const module = url.split('#')[0].split('/').at(-1);
  return (
    <div className="flex min-w-0 flex-col gap-1 px-1 py-0.5 [overflow-wrap:anywhere]">
      <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
        <code className="font-semibold">{entry.name}</code>
        <span className="text-xs text-fd-muted-foreground">std/{module}</span>
        {alias && <span className="text-xs text-fd-muted-foreground">also <code>{alias}</code></span>}
        {entry.cost && (
          <span className="ms-auto rounded-md bg-fd-muted px-1.5 py-0.5 text-xs text-fd-foreground">
            {entry.cost}
          </span>
        )}
      </div>
      {entry.summary && <div className="line-clamp-2 text-sm text-fd-muted-foreground">{entry.summary}</div>}
      {entry.call && (
        <code className="text-xs leading-5">
          {entry.call}
          {entry.gives && <span className="text-fd-muted-foreground"> → {entry.gives}</span>}
        </code>
      )}
    </div>
  );
}

// Fumadocs' default dialog, except that Ctrl/Cmd-click or a middle click on a
// result opens it in a new tab, the way a link would.
function Item({ item, onClick }: { item: SearchItemType & Pick<Result, 'entry' | 'alias' | 'detail'>; onClick: () => void }) {
  const url = 'url' in item ? item.url : undefined;
  const newTab = (e: MouseEvent) => {
    if (!url) return false;
    e.preventDefault();
    window.open(url, '_blank', 'noopener');
    return true;
  };
  return (
    <SearchDialogListItem
      item={item}
      data-url={url}
      onClick={(e: MouseEvent) => ((e.metaKey || e.ctrlKey) && newTab(e)) || onClick()}
      onAuxClick={(e: MouseEvent) => e.button === 1 && newTab(e)}
    >
      {item.detail && 'content' in item ? (
        <div className="flex min-w-0 flex-col gap-1 px-1 py-0.5 [overflow-wrap:anywhere]">
          <div className="font-semibold">
            {url?.startsWith('/errors/') ? <><code>{item.id}</code> · {item.content}</> : <code>{item.content}</code>}
          </div>
          <div className="text-sm text-fd-muted-foreground">{item.detail}</div>
        </div>
      ) : url && item.entry ? <LibraryRow entry={item.entry} alias={item.alias} url={url} /> : undefined}
    </SearchDialogListItem>
  );
}

let worker: Worker | undefined;
function start() {
  if (worker) return worker;
  const running = new Worker(new URL('../lib/search.worker.ts', import.meta.url), { type: 'module' });
  running.onerror = (event) => {
    event.preventDefault();
    running.terminate();
    if (worker === running) worker = undefined;
  };
  worker = running;
  return running;
}

const client = {
  deps: [],
  search(query: string) {
    return new Promise<Result[]>((resolve, reject) => {
      const running = start();
      const { port1, port2 } = new MessageChannel();
      const finish = (rows: Result[] | null) => {
        running.removeEventListener('error', fail);
        port1.close();
        if (rows) resolve(rows);
        else reject(new Error('Search unavailable'));
      };
      const fail = () => finish(null);
      running.addEventListener('error', fail);
      port1.onmessageerror = fail;
      port1.onmessage = (event) => finish(event.data);
      running.postMessage(query, [port2]);
    });
  },
};

function Results() {
  const { data } = useSearch();
  // A new result set starts at the top, independent of pending wheel scroll.
  return (
    <SearchDialogList key={data?.query} Item={Item} className="flex h-auto min-h-0 flex-col [&_[role=listbox]]:overscroll-contain" />
  );
}

export default function Search(props: SharedProps) {
  useEffect(() => {
    if (!props.open) return;
    try {
      start();
    } catch {
      // Prewarming is optional. The query retries and reports a blocked worker.
    }
  }, [props.open]);
  const search = useDocsSearch({ client });
  return (
    <SearchDialog {...search} {...props}>
      <SearchDialogOverlay />
      <SearchDialogContent className="flex max-h-[calc(100dvh-2rem)] flex-col md:top-[max(1rem,calc(50dvh-250px))]">
        <SearchDialogHeader>
          <SearchDialogIcon />
          <SearchDialogInput />
          <SearchDialogClose />
        </SearchDialogHeader>
        <Results />
      </SearchDialogContent>
    </SearchDialog>
  );
}
