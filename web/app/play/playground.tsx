'use client';

import { Account } from './account';
import { Workbench } from './workbench';
import { useLibrary } from './use-library';
import { BookOpen, ChevronDown, Loader2, PanelLeft, TriangleAlert } from 'lucide-react';
import { Popover } from 'radix-ui';
import { useEffect, useState } from 'react';
import { preload, preloadModule } from 'react-dom';
import { Runner } from '@/components/runner';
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
import type { Seed } from '@/lib/migrate-draft';
import { decodeShare, parseSnapshot } from '@/lib/share';
import type { Example } from '@/lib/play-examples';

interface Preview {
  examples: Example[];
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
  const warning = crash || (problem && `${loaded ? 'Using previous build' : 'Preview unavailable'} — ${problem}`);
  return { current, pending: !!initial && !loaded, warning };
}

function PreviewStatus({ warning, progress, details }: { warning?: string; progress?: string; details?: string }) {
  const message = warning || progress;
  return (
    <div className="size-8 shrink-0">
      <span className="sr-only" role="status">{message}</span>
      {message && (
        <Popover.Root>
          <Popover.Trigger asChild>
            <Button variant="ghost" size="icon-sm" aria-label={message} title={message}>
              {warning
                ? <TriangleAlert className="text-amber-800 dark:text-amber-400" />
                : <Loader2 className="motion-safe:animate-spin text-muted-foreground" />}
            </Button>
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Content aria-label="Preview status" tabIndex={0} align="start" sideOffset={6} collisionPadding={12}
              className="z-50 max-h-[var(--radix-popover-content-available-height)] w-[min(28rem,92vw)] overflow-auto rounded-lg border bg-popover p-3 text-sm text-popover-foreground shadow-lg">
              <p className="wrap-anywhere">{message}</p>
              {details && (
                <details className="mt-2">
                  <summary className="cursor-pointer">Build output</summary>
                  <pre tabIndex={0} className="mt-2 max-h-60 overflow-auto whitespace-pre-wrap wrap-anywhere text-xs">{details}</pre>
                </details>
              )}
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
      )}
    </div>
  );
}

export function Playground({ examples, preview }: { examples: Example[]; preview?: Preview }) {
  const { current, pending, warning } = usePreview(preview);
  const picker = current?.examples ?? examples;
  if (!preview) {
    preloadModule('/wasm/cpl.js');
    preload('/wasm/cpl.wasm', { as: 'fetch', crossOrigin: 'anonymous', type: 'application/wasm' });
  }
  const [openingExamples] = useState(examples);
  const [initial, setInitial] = useState<Seed | null>(null);
  const ws = useLibrary(initial);
  const [wide, setWide] = useState(false);
  const [sidebar, toggle] = useState(false);
  useEffect(() => {
    const screen = matchMedia('(min-width: 64rem)');
    const update = () => {
      setWide(screen.matches);
      toggle(screen.matches);
    };
    update();
    screen.addEventListener('change', update);
    return () => screen.removeEventListener('change', update);
  }, []);
  const [notice, setNotice] = useState('');
  useEffect(() => {
    const idParam = new URLSearchParams(location.search).get('example');
    const demo = openingExamples.find(item => item.id === idParam);
    const start = demo ?? openingExamples[0];
    const fallback = { src: start?.source ?? '', in: start?.stdin ?? '', example: demo?.id };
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
    <main className="mx-auto w-full max-w-[112rem] px-2 py-2 sm:px-4">
      <div className="mb-2 flex items-center gap-1 sm:gap-2">
        <Button size="sm" variant="ghost" aria-label="Toggle workspace" title="Files and problems"
          aria-expanded={sidebar} onClick={() => toggle(!sidebar)}>
          <PanelLeft /><span className="lg:hidden">Workspace</span>
        </Button>
        <h1 className="sr-only text-base font-semibold tracking-tight lg:not-sr-only">Playground</h1>
        {preview && <PreviewStatus warning={warning} progress={current?.build ? undefined : current?.progress} details={current?.details} />}
        <div className="ml-auto min-w-0">
          {ws.file && ws.examples[ws.file.id] ? <span className="block truncate text-xs text-muted-foreground" title="Edits last until you close this example or reload">
            <span className="hidden sm:inline">Temporary example · </span>Unsaved
          </span> : ws.ready && <span title={ws.status} className="flex items-center gap-1.5 text-xs text-muted-foreground">
            <span className={'size-1.5 shrink-0 rounded-full ' + (ws.error ? 'bg-destructive' :
              ws.status === 'Synced' || ws.status === 'Saved locally' ? 'bg-emerald-500' : 'bg-amber-500')} />
            <span className="truncate">{ws.error ? 'Unsaved' : ws.status}</span>
          </span>}
        </div>
        <DropdownMenu>
          <DropdownMenuTrigger asChild disabled={!initial || !picker.length || !ws.ready}>
            <Button variant="ghost" size="sm" data-examples={picker.length} aria-label="Load an example" title="Load an example">
              <BookOpen /><span className="hidden sm:inline">Examples</span><ChevronDown className="hidden sm:block" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {picker.map((e) => (
              <DropdownMenuItem
                key={e.id}
                onSelect={() => {
                  setNotice('');
                  ws.example({ src: e.source, in: e.stdin }, e.id + '.cp');
                }}
              >
                {e.title}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
        {ws.ready && <Account ws={ws} />}
      </div>
      {notice && <p className="mb-3 text-sm text-muted-foreground">{notice}</p>}
      {ws.error && <p role="alert" className="mb-2 text-sm text-destructive">{ws.error} <button className="underline" onClick={ws.flush}>Retry</button></p>}
      {ws.ready ? <Workbench ws={ws} wide={wide} sidebar={sidebar} toggle={toggle}>
        {ws.file && <Runner key={ws.file.id} className="rounded-t-none" source={ws.file.starter?.source ?? ''} cases={ws.file.starter?.cases ?? [{ input: '' }]}
          compilerPending={pending} playgroundLink={false} shareMenu checkOnLoad build />}
      </Workbench> : <PlaygroundPlaceholder />}
    </main>
  );
}
