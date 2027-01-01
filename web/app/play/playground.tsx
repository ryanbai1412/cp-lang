'use client';

import { ChevronDown } from 'lucide-react';
import { useEffect, useState } from 'react';
import { preload, preloadModule } from 'react-dom';
import { decodeShare, Runner } from '@/components/runner';
import { PlaygroundPlaceholder } from '@/components/sample-panel';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { tools } from '@/lib/tools';
import type { Generator } from '@/lib/stress';
import type { Sample } from '@/lib/cases';
import { parseSnapshot } from '@/worker/share';

const compilerVersion = tools.version.replace(/^cpl /, '');

export interface Example {
  id: string;
  title: string;
  source: string;
  stdin: string;
}

export function Playground({ examples, generator }: { examples: Example[]; generator: Generator }) {
  // This route always checks on mount. Start the same fetch before hydration.
  preloadModule('/wasm/cpl.js');
  preload('/wasm/cpl.wasm', { as: 'fetch', crossOrigin: 'anonymous', type: 'application/wasm' });
  const [initial, setInitial] = useState<{ src: string; in: string; cases?: Sample[] } | null>(null);
  const [notice, setNotice] = useState('');
  useEffect(() => {
    const fallback = { src: examples[0].source, in: examples[0].stdin };
    const id = /^\/p\/([0-9A-Za-z]{10})\/?$/.exec(location.pathname)?.[1];
    if (!id) return setInitial(decodeShare(location.hash) ?? fallback);
    const pending = new AbortController();
    fetch(`/api/p/${id}`, { signal: AbortSignal.any([pending.signal, AbortSignal.timeout(10_000)]) })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((raw) => {
        if (pending.signal.aborted) return;
        const s = parseSnapshot(raw);
        if (!s) throw new Error('Invalid shared program');
        if (s.version !== compilerVersion) setNotice(`Made with cpl ${s.version}; running on cpl ${compilerVersion}.`);
        setInitial({ src: s.src, in: s.in, cases: s.cases });
      })
      .catch(() => {
        if (pending.signal.aborted) return;
        setNotice('This share link could not be loaded.');
        setInitial(fallback);
      });
    return () => pending.abort();
  }, [examples]);
  return (
    <main className="container mx-auto max-w-6xl px-4 py-3 sm:py-6">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-3 sm:mb-4 sm:items-end">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Playground</h1>
          <p className="mt-1 hidden text-sm text-muted-foreground sm:block">
            The real compiler, running in your browser.
          </p>
        </div>
        <DropdownMenu>
          <DropdownMenuTrigger asChild disabled={!initial}>
            <Button variant="outline" size="sm">
              Load an example <ChevronDown />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {examples.map((e) => (
              <DropdownMenuItem
                key={e.id}
                onSelect={() => {
                  setNotice('');
                  setInitial({ src: e.source, in: e.stdin });
                }}
              >
                {e.title}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {notice && <p className="mb-3 text-sm text-muted-foreground">{notice}</p>}
      {initial ? (
        <Runner key={JSON.stringify(initial)} source={initial.src} cases={initial.cases ?? [{ input: initial.in }]}
          generator={generator} playgroundLink={false} shareMenu checkOnLoad build />
      ) : <PlaygroundPlaceholder />}
    </main>
  );
}
