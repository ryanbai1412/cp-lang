'use client';

import { Loader2, Play, RotateCcw, Share2, Square, Type } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { CodeEditor } from '@/components/editor/code-editor';
import { inlayHintsOn, setInlayHints } from '@/components/editor/intelligence';
import { type Status, StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { useDraft } from '@/lib/draft';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { cpl, severity, stop, type LspDiagnostic } from '@/lib/cpl';
import { tools } from '@/lib/tools';
import { cn } from '@/lib/utils';

const compilerVersion = tools.version.replace(/^cpl /, '');

export interface RunnerProps {
  source: string;
  /** Lines run before `source`, shown collapsed: the shared setup of a doc example. */
  setup?: string;
  stdin?: string;
  status?: Status;
  caption?: string;
  className?: string;
  editorHeight?: string;
  playgroundLink?: boolean;
  shareMenu?: boolean;
  checkOnLoad?: boolean;
  /** A doc example: no input box, and output only once it has run. */
  compact?: boolean;
  /** Offer Run (default true). */
  run?: boolean;
}

type Result =
  | { kind: 'idle' }
  | { kind: 'running' }
  | { kind: 'output'; stdout: string; stderr: string; ok: boolean; diagnostics: LspDiagnostic[] }
  | { kind: 'error'; message: string };

export function formatDiagnostics(diagnostics: LspDiagnostic[]): string {
  return diagnostics
    .map((d) => `${severity(d)}[${d.code}]: ${d.message.replace(/\n/g, '\n  ')}\n  --> line ${d.range.start.line + 1}`)
    .join('\n\n');
}

export function Runner({ source: initial, setup = '', stdin: initialStdin = '', status, caption, className, editorHeight, playgroundLink = true,
  shareMenu = false, checkOnLoad = false, compact = false, run: runnable = true }: RunnerProps) {
  const [source, setSource] = useDraft(initial, `src:${setup}`);
  const [stdin, setStdin] = useDraft(initialStdin, `in:${initial}`);
  const program = setup ? `${setup}\n${source}` : source;
  const [result, setResult] = useState<Result>({ kind: 'idle' });
  const [tab, setTab] = useState('output');

  const run = useCallback(async () => {
    setTab('output');
    setResult({ kind: 'running' });
    try {
      const r = await cpl.run(program, stdin);
      setResult({ kind: 'output', stdout: r.stdout, stderr: r.stderr, ok: r.ok, diagnostics: r.diagnostics });
    } catch (e) {
      setResult({ kind: 'error', message: (e as Error).message });
    }
  }, [program, stdin]);

  const share = typeof window === 'undefined' ? '' : encodeShare(program, stdin);
  const [hints, setHints] = useState(true);
  useEffect(() => setHints(inlayHintsOn()), []);

  return (
    <div className={cn('not-prose overflow-hidden rounded-xl border bg-card text-card-foreground shadow-sm', className)}>
      <div className="flex flex-wrap items-center gap-2 border-b px-3 py-2">
        {runnable && (
          <Button size="sm" onClick={run} disabled={result.kind === 'running'}>
            {result.kind === 'running' ? <Loader2 className="animate-spin" /> : <Play />}
            Run
          </Button>
        )}
        {result.kind === 'running' && (
          <Button size="sm" variant="ghost" onClick={() => (stop(), setResult({ kind: 'idle' }))}>
            <Square /> Stop
          </Button>
        )}
        <Button size="sm" variant="ghost" onClick={() => { setSource(initial); setStdin(initialStdin); }} title="Reset">
          <RotateCcw />
        </Button>
        <div className="ml-auto flex items-center gap-2">
          <Button
            size="sm"
            variant={hints ? 'secondary' : 'ghost'}
            aria-pressed={hints}
            onClick={() => { setInlayHints(!hints); setHints(!hints); }}
            title={hints ? 'Hide inlay type hints' : 'Show inlay type hints'}
          >
            <Type />
          </Button>
          {status && <StatusBadge status={status} />}
          {shareMenu && <ShareMenu source={program} stdin={stdin} />}
          {playgroundLink && (
            <Button size="sm" variant="outline" asChild>
              <a href={`/play#${share}`} suppressHydrationWarning>Open in playground</a>
            </Button>
          )}
        </div>
      </div>
      {setup && (
        <details className="border-b px-3 py-2 text-xs">
          <summary className="cursor-pointer text-muted-foreground">Setup ({setup.split('\n').length} lines)</summary>
          <pre tabIndex={0} className="mt-2 overflow-x-auto font-mono">{setup}</pre>
        </details>
      )}
      <CodeEditor value={source} onChange={setSource} onRun={run} minHeight={editorHeight} className="border-b" checkOnLoad={checkOnLoad} prefix={setup} />
      {compact && initialStdin && (
        <details className="border-b px-3 py-2 text-xs">
          <summary className="cursor-pointer text-muted-foreground">Input ({stdin.trimEnd().split('\n').length} lines)</summary>
          <Textarea value={stdin} onChange={(e) => setStdin(e.target.value)} className="mt-2 min-h-16 font-mono text-xs" spellCheck={false} />
        </details>
      )}
      {compact ? (
        result.kind !== 'idle' && (
          <div className="px-3 py-2 text-xs">
            <Output result={result} />
          </div>
        )
      ) : (
      <Tabs value={tab} onValueChange={setTab} className="gap-0">
        <TabsList className="m-2">
          <TabsTrigger value="output">Run</TabsTrigger>
        </TabsList>
        <TabsContent value="output" className="grid gap-3 px-3 pb-3 sm:grid-cols-2">
          <label className="flex min-w-0 flex-col gap-1 text-xs text-muted-foreground">
            Input
            <Textarea value={stdin} onChange={(e) => setStdin(e.target.value)} className="min-h-16 flex-1 font-mono text-xs text-foreground" spellCheck={false} />
          </label>
          <div className="flex min-w-0 flex-col gap-1 text-xs text-muted-foreground">
            Output
            <Output result={result} />
          </div>
        </TabsContent>
      </Tabs>
      )}
      {caption && <p className="border-t px-3 py-2 text-sm text-muted-foreground">{caption}</p>}
    </div>
  );
}

function Output({ result }: { result: Result }) {
  const box = 'min-h-16 max-h-64 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap';
  if (result.kind === 'idle') return <pre className={cn(box, 'text-muted-foreground')}>Press Run (Ctrl+Enter).</pre>;
  if (result.kind === 'running') return <pre className={cn(box, 'text-muted-foreground')}>Loading the compiler and running…</pre>;
  if (result.kind === 'error') return <pre className={cn(box, 'text-destructive')} role="status">{result.message}</pre>;
  const errors = result.diagnostics.length ? formatDiagnostics(result.diagnostics) : result.stderr;
  return (
    <pre tabIndex={0} className={box} role="status">
      {result.stdout}
      {errors && <span className={result.ok ? 'text-muted-foreground' : 'text-destructive'}>{(result.stdout ? '\n' : '') + errors}</span>}
    </pre>
  );
}

export function encodeShare(source: string, stdin: string): string {
  const bytes = new TextEncoder().encode(JSON.stringify({ v: 1, src: source, in: stdin }));
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return `c=${btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')}`;
}

export function decodeShare(hash: string): { src: string; in: string } | null {
  const m = /(?:^#?|&)c=([^&]+)/.exec(hash);
  if (!m) return null;
  try {
    const bin = atob(m[1].replace(/-/g, '+').replace(/_/g, '/'));
    const data = JSON.parse(new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0))));
    return { src: String(data.src ?? ''), in: String(data.in ?? '') };
  } catch {
    return null;
  }
}

function ShareMenu({ source, stdin }: { source: string; stdin: string }) {
  const [note, setNote] = useState('');
  const copy = async (url: string, what: string) => {
    await navigator.clipboard.writeText(url);
    history.replaceState(null, '', url);
    setNote(`${what} copied`);
  };
  const short = async () => {
    setNote('Creating…');
    try {
      const r = await fetch('/api/share', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ src: source, in: stdin, version: compilerVersion }),
      });
      if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error ?? r.statusText);
      const { url } = (await r.json()) as { url: string };
      await copy(new URL(url, location.origin).toString(), 'Short link');
    } catch {
      // The full link needs no service (site/R17).
      await copy(`${location.origin}/play#${encodeShare(source, stdin)}`, "Short links are down; full link");
    }
  };
  return (
    <>
      {note && (
        <span className="text-xs text-muted-foreground" aria-live="polite">
          {note}
        </span>
      )}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button size="sm" variant="outline">
            <Share2 /> Share
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem onSelect={() => copy(`${location.origin}/play#${encodeShare(source, stdin)}`, 'Link')}>
            Copy link (stays in the URL)
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={short}>Create short link (for chat)</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}
