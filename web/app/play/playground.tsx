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
import { compilerVersion, activateCompiler } from '@/lib/cpl';
import { onBroken, reconnect } from '@/lib/lsp';
import type { Generator } from '@/lib/stress';
import type { Sample } from '@/lib/cases';
import { parseSnapshot } from '@/worker/share';

export interface Example {
  id: string;
  title: string;
  source: string;
  stdin: string;
}

interface Preview {
  examples: Example[];
  generator?: Generator;
  build?: string;
  version: string;
  progress?: string;
  error?: string;
  details?: string;
}

function usePreview(initial?: Preview) {
  const [current, setCurrent] = useState(initial);
  const [error, setError] = useState('');
  const [crash, setCrash] = useState('');
  const [loaded, setLoaded] = useState('');
  useEffect(() => {
    if (!initial) return;
    let stopped = false;
    let previous = '';
    let timer: ReturnType<typeof setTimeout>;
    const unsubscribe = onBroken((message) => setCrash(`Compiler stopped: ${message}`));
    async function update(next?: Preview) {
      try {
        if (!next) {
          const response = await fetch('/wasm/status.json', { cache: 'no-store', signal: AbortSignal.timeout(5000) });
          if (!response.ok) throw new Error(`Preview server returned HTTP ${response.status}`);
          const body = await response.text();
          if (body === previous) {
            setError('');
            return;
          }
          next = JSON.parse(body) as Preview;
        }
        if (stopped) return;
        if (next.build) {
          if (await activateCompiler(next.build, next.version)) {
            setCrash('');
            await reconnect();
          }
          setLoaded(next.build);
        }
        previous = JSON.stringify(next);
        setCurrent(next);
        setError('');
      } catch (e) {
        setError(`Preview update failed: ${(e as Error).message}. Retrying…`);
      } finally {
        if (!stopped) timer = setTimeout(update, 1200);
      }
    }
    void update(initial);
    return () => {
      stopped = true;
      clearTimeout(timer);
      unsubscribe();
    };
  }, [initial]);
  const problem = error || current?.error;
  const message = problem
    ? `${loaded ? 'Using previous build' : 'Preview unavailable'} — ${problem}`
    : current?.progress;
  return { current, pending: !!initial && !loaded, message: crash || message };
}

export function Playground({ examples, generator, preview }: { examples: Example[]; generator?: Generator; preview?: Preview }) {
  const { current, pending, message } = usePreview(preview);
  const picker = current?.examples ?? examples;
  if (!preview) {
    preloadModule('/wasm/cpl.js');
    preload('/wasm/cpl.wasm', { as: 'fetch', crossOrigin: 'anonymous', type: 'application/wasm' });
  }
  const [openingExamples] = useState(examples);
  const [initial, setInitial] = useState<{ src: string; in: string; cases?: Sample[] } | null>(null);
  const [notice, setNotice] = useState('');
  useEffect(() => {
    const fallback = { src: openingExamples[0]?.source ?? '', in: openingExamples[0]?.stdin ?? '' };
    const id = /^\/p\/([0-9A-Za-z]{10})\/?$/.exec(location.pathname)?.[1];
    if (!id) return setInitial(decodeShare(location.hash) ?? fallback);
    const pending = new AbortController();
    fetch(`/api/p/${id}`, { signal: AbortSignal.any([pending.signal, AbortSignal.timeout(10_000)]) })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((raw) => {
        if (pending.signal.aborted) return;
        const s = parseSnapshot(raw);
        if (!s) throw new Error('Invalid shared program');
        const version = compilerVersion.replace(/^cpl /, '');
        if (version && s.version !== version) setNotice(`Made with cpl ${s.version}; running on cpl ${version}.`);
        setInitial({ src: s.src, in: s.in, cases: s.cases });
      })
      .catch(() => {
        if (pending.signal.aborted) return;
        setNotice('This share link could not be loaded.');
        setInitial(fallback);
      });
    return () => pending.abort();
  }, [openingExamples]);
  return (
    <main className="mx-auto w-full max-w-6xl px-4 py-3 sm:py-6">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-3 sm:mb-4">
        <h1 className="text-2xl font-semibold tracking-tight">Playground</h1>
        <DropdownMenu>
          <DropdownMenuTrigger asChild disabled={!initial || !picker.length}>
            <Button variant="outline" size="sm" data-examples={picker.length}>
              Load an example <ChevronDown />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {picker.map((e) => (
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
      {message && <p role="status" className="mb-2 break-words text-sm">{message}</p>}
      {current?.details && (
        <details className="mb-3 text-sm">
          <summary className="cursor-pointer">Build output</summary>
          <pre tabIndex={0} className="max-h-48 overflow-auto whitespace-pre-wrap">{current.details}</pre>
        </details>
      )}
      {notice && <p className="mb-3 text-sm text-muted-foreground">{notice}</p>}
      {initial ? (
        <Runner key={JSON.stringify(initial)} source={initial.src} cases={initial.cases ?? [{ input: initial.in }]}
          compilerPending={pending} generator={current?.generator ?? generator} playgroundLink={false} shareMenu checkOnLoad build />
      ) : <PlaygroundPlaceholder />}
    </main>
  );
}
