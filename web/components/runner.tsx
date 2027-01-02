'use client';

import { AlignLeft, Bug, Code, Copy, Ellipsis, Loader2, Maximize2, Minimize2, Play, RotateCcw, Share2, Square } from 'lucide-react';
import dynamic from 'next/dynamic';
import { Dialog } from 'radix-ui';
import { toast } from 'sonner';
import type { Recording } from './debug-panel';
import { DiagnosticText } from './diagnostic-text';
import { usePlayTools } from './use-play-tools';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { CodeEditor } from '@/components/editor/code-editor';
import { SettingsButton } from '@/components/editor/settings';
import { CaseSummary, PlaygroundSplit, SamplePanel, sampleText } from '@/components/sample-panel';
import { useSamples, type Samples } from '@/components/use-samples';
import { bandStyle } from './test-bands';
import { outputBands, wholeLines } from '@/lib/multitest';
import { type Status, StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/hint';
import { CompilerPhase, CompilerStatus } from './compiler-status';
import { Shortcut } from '@/components/ui/shortcut';
import { useDraft } from '@/lib/draft';
import { defaults } from '@/lib/editor-settings';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Textarea } from '@/components/ui/textarea';
import { MAX_CASES, parseCases, type CaseResult, type Difference, type Sample } from '@/lib/cases';
import { compilerVersion, RUN_MS, run as runProgram, build as buildCpp, severity, type BuildResult, type JobPhase, type Ran, type LspDiagnostic } from '@/lib/cpl';
import { cn } from '@/lib/utils';

const DebugPanel = dynamic(() => import('./debug-panel'));
const StressPanel = dynamic(() => import('./stress-panel'));

export interface RunnerProps {
  source: string;
  /** Lines run before `source`, shown collapsed: the shared setup of a doc example. */
  setup?: string;
  stdin?: string;
  cases?: Sample[];
  status?: Status;
  caption?: string;
  className?: string;
  editorHeight?: string;
  playgroundLink?: boolean;
  shareMenu?: boolean;
  compilerPending?: boolean;
  checkOnLoad?: boolean;
  /** A doc example: no input box, and output only once it has run. */
  compact?: boolean;
  /** Offer Run (default true). */
  run?: boolean;
  /** Offer Copy C++: builds the program to the C++ its judge takes and copies it. */
  build?: boolean;
}

type Result = { kind: 'idle' } | { kind: 'running'; phase?: JobPhase } | CaseResult;

type Built =
  | { kind: 'idle' }
  | { kind: 'building'; phase?: JobPhase }
  | (Extract<BuildResult, { kind: 'built' }> & { source: string; copied: boolean })
  | { kind: 'diagnostics'; diagnostics: LspDiagnostic[]; source: string }
  | { kind: 'error'; message: string; source: string };

export function formatDiagnostics(diagnostics: LspDiagnostic[]): string {
  return diagnostics
    .map((d) => `${severity(d)}[${d.code}]: ${d.message.replace(/\n/g, '\n  ')}\n  --> line ${d.range.start.line + 1}`)
    .join('\n\n');
}

export function Runner(props: RunnerProps) {
  return props.compact ? <Example {...props} /> : <Workspace {...props} />;
}

// Reference pages can have hundreds of examples. Leave their text searchable and
// reserve the toolbar and line heights, but only start editors near the viewport.
function Example(props: RunnerProps) {
  const host = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState<'nearby' | 'requested'>();
  useEffect(() => {
    if (active === 'requested') host.current?.querySelector<HTMLElement>('.cm-content')?.focus();
    if (active) return;
    if (!('IntersectionObserver' in window)) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setActive((value) => value ?? 'nearby');
    }, { rootMargin: '600px' });
    observer.observe(host.current!);
    return () => observer.disconnect();
  }, [active]);
  return (
    <div ref={host} className="not-prose">
      {active ? <Workspace {...props} /> : (
        <button type="button" onClick={() => setActive('requested')} onFocus={() => setActive('requested')}
          className="block w-full overflow-hidden rounded-xl border bg-card text-left shadow-sm">
          <span className="block h-12 border-b" />
          {props.setup && <span className="block h-8 border-b" />}
          <span className="sr-only">Edit example: </span>
          <span className="block whitespace-pre px-10 py-3 font-mono leading-[1.6]" style={{ fontSize: defaults.fontSize }}>{props.source}</span>
        </button>
      )}
    </div>
  );
}

function Workspace({ source: initial, setup = '', stdin: initialStdin = '', cases, status, caption, className, editorHeight, playgroundLink = true,
  shareMenu = false, compilerPending = false, checkOnLoad = false, compact = false, run: runnable = true, build: buildable = false }: RunnerProps) {
  const legacy = useMemo(() => cases && ({ initial, scope: `src:${setup}`, convert: (src: string) => src }), [cases, initial, setup]);
  const [source, setSource] = useDraft(initial, `src:${cases ? JSON.stringify(cases) : setup}`, legacy, 'source');
  const program = setup ? `${setup}\n${source}` : source;
  const samples = useSamples(program, initial, initialStdin, cases);
  const { result, running, busy } = samples;
  const stdin = samples.cases[0].input;
  const setStdin = (input: string) => samples.edit({ input });

  const [built, setBuilt] = useState<Built>({ kind: 'idle' });
  const [viewCpp, setViewCpp] = useState(false);
  const copyButton = useRef<HTMLButtonElement>(null);
  const copyToast = useRef<string | number>(undefined);
  useEffect(() => () => {
    if (copyToast.current !== undefined) toast.dismiss(copyToast.current);
  }, []);
  const copyCpp = useCallback(async () => {
    if (copyToast.current !== undefined) toast.dismiss(copyToast.current);
    setViewCpp(false);
    setBuilt({ kind: 'building' });
    try {
      const r = await buildCpp(program, phase => setBuilt({ kind: 'building', phase }));
      if (r.kind !== 'built') return setBuilt({ ...r, source: program });
      let copied = false;
      try {
        await navigator.clipboard.writeText(r.cpp);
        copied = true;
      } catch {
        // Clipboard access can be missing entirely or denied by the browser.
      }
      setBuilt({ ...r, source: program, copied });
      if (!copyButton.current) return;
      if (!copied) setViewCpp(true);
      else {
        const notify = r.fit === 'fits' ? toast.success : toast.warning;
        copyToast.current = notify('C++ copied', {
          description: sizeVerdict(r),
          action: { label: 'View code', onClick: () => setViewCpp(true) },
        });
      }
    } catch (e) {
      setBuilt({ kind: 'error', message: (e as Error).message, source: program });
    }
  }, [program]);

  const panel = usePlayTools(cases && !compilerPending ? program : undefined);
  const [recording, setRecording] = useState<Recording>();
  const [stressInput, setStressInput] = useState<string>();
  const [debugError, setDebugError] = useState('');
  const [line, highlight] = useState<number>();
  const selectedInput = samples.cases[samples.active].input;
  const caseNumber = samples.active + 1;
  function record(input: string, number?: number) {
    setStressInput(number === undefined ? input : undefined);
    setDebugError('');
    void panel.start(async signal => {
      const limits = { steps: 1_000_000_000, outputBytes: 1 << 20 };
      const result = await runProgram(program, input, limits, signal, 'debug');
      if (signal.aborted) return;
      if (result.kind === 'diagnostics') return setDebugError(formatDiagnostics(result.diagnostics));
      if (!result.recording) return setDebugError('Reload the page to use a compiler with recording support.');
      setRecording({
        id: (recording?.id ?? 0) + 1,
        source: program, input, number, selectedCase: caseNumber, result, trace: result.recording,
        version: compilerVersion, limits, timeout: RUN_MS,
      });
    }, setDebugError);
  }
  const [openedStress, setOpenedStress] = useState(false);
  const navigate = useRef<((pos: number, insert?: string) => void) | null>(null);
  const unavailable = compilerPending || running !== null || built.kind === 'building';
  const run = (only?: number) => {
    if (!runnable || unavailable || panel.busy) return;
    panel.select('Tests');
    void samples.execute(only);
  };
  const share = !playgroundLink || typeof window === 'undefined' ? '' : encodeShare(program, stdin);
  const format = useRef<(() => boolean) | null>(null);
  const report = useRef<(() => void) | null>(null);
  const [expanded, setExpanded] = useState(false);
  const expandLabel = expanded ? 'Restore playground' : 'Expand playground';
  useEffect(() => {
    if (!expanded) return;
    const root = document.documentElement;
    root.classList.add('overflow-hidden');
    return () => root.classList.remove('overflow-hidden');
  }, [expanded]);
  const editor = <CodeEditor value={source} onChange={setSource} onRun={run} minHeight={editorHeight}
    recorded={panel.panel === 'Debug' && recording?.source === program ? line : undefined}
    navigateRef={navigate} reportRef={report} reportContext={{
      sample: samples.cases[samples.active],
      status: running === samples.active ? 'Running' : samples.current.status,
      output: reportOutput(result),
    }}
    className={cases ? 'h-full' : 'border-b'} checkOnLoad={checkOnLoad} prefix={setup} formatRef={format} />;

  return (
    <div className={cn('not-prose overflow-hidden rounded-xl border bg-card text-card-foreground shadow-sm', className,
      expanded && 'fixed inset-1 z-45 flex flex-col shadow-[0_0_0_100vmax_var(--background)] sm:inset-3 lg:inset-4')}
      data-expanded={expanded || undefined}
      onKeyDownCapture={(e) => {
        if (!cases || !e.currentTarget.contains(e.target as Node)) return;
        if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
          if (panel.panel === 'Stress' && (e.target as HTMLElement).closest('section[aria-label="Stress"]')) return;
          e.preventDefault();
          e.stopPropagation();
          run(e.shiftKey ? samples.active : undefined);
        } else if (e.altKey && /^Digit[1-9]$/.test(e.code)) {
          const i = Number(e.code.slice(-1)) - 1;
          if (i < samples.cases.length) {
            e.preventDefault();
            panel.select('Tests');
            samples.select(i);
          }
        }
      }}>
      <div className={cn('flex flex-wrap items-center gap-1 border-b p-2 sm:gap-2 sm:px-3',
        cases && 'max-sm:gap-0.5 max-sm:px-1 max-sm:[&>button]:px-1 max-sm:[&>button[aria-label]]:w-7')}>
        {runnable && (
          <Hint label={busy ? 'Stop' : samples.cases.length > 1 ? 'Run every case' : 'Run'}
            shortcut={!busy ? 'Mod+Enter' : undefined}>
            <Button size="sm" onClick={() => busy ? samples.stop() : run()} aria-busy={running !== null}
              disabled={running === null && (unavailable || panel.busy)}
              variant={!busy ? 'default' : 'destructive'}>
              {busy ? <Square className={cases && 'max-sm:hidden'} /> : <Play className={cases && 'max-sm:hidden'} />}
              <span className="grid">
                <span className={cn('col-start-1 row-start-1', busy && 'invisible')}>{samples.cases.length > 1 ? 'Run all' : 'Run'}</span>
                <span className={cn('col-start-1 row-start-1', !busy && 'invisible')}>Stop</span>
              </span>
            </Button>
          </Hint>
        )}
        {buildable && (
          <Hint label="Build the C++ a judge takes and copy it">
            <Button ref={copyButton} size="sm" variant="ghost" onClick={copyCpp} disabled={unavailable || panel.busy}
              aria-busy={built.kind === 'building'}>
              {built.kind === 'building' ? <Loader2 className={cn('animate-spin', cases && 'max-sm:hidden')} /> : <Copy className={cases && 'max-sm:hidden'} />}
              <span className="relative">
                <span className={cn(cases && built.kind === 'building' && 'max-sm:opacity-0')}>Copy C++</span>
                {cases && built.kind === 'building' && <Loader2 className="absolute inset-0 m-auto animate-spin sm:hidden" />}
              </span>
            </Button>
          </Hint>
        )}
        <Hint label="Format" shortcut="Shift+Alt+F">
          <Button size="icon-sm" variant="ghost" disabled={compilerPending} onClick={() => format.current?.()} aria-label="Format">
            <AlignLeft />
          </Button>
        </Hint>
        <div className="ml-auto" />
        <SettingsButton />
        <DropdownMenu>
          <Hint label="More actions">
            <DropdownMenuTrigger asChild>
              <Button size="icon-sm" variant="ghost" aria-label="More actions"><Ellipsis /></Button>
            </DropdownMenuTrigger>
          </Hint>
          <DropdownMenuContent align="end">
            {built.kind === 'built' && <DropdownMenuItem onSelect={() => setViewCpp(true)}>
              <Code /> View last generated C++
            </DropdownMenuItem>}
            <DropdownMenuItem onSelect={() => report.current?.()} aria-keyshortcuts="Alt+Shift+R">
              <Bug /> Report editor issue
              <DropdownMenuShortcut><Shortcut combo="Shift+Alt+R" /></DropdownMenuShortcut>
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive" onSelect={() => { panel.select('Tests'); setSource(initial); samples.reset(); }}>
              <RotateCcw /> Reset code and cases
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        {status && <StatusBadge status={status} />}
        {shareMenu && <ShareMenu source={program} stdin={stdin} cases={cases && samples.cases} />}
        {cases && (
          <Hint label={expandLabel}>
            <Button size="icon-sm" variant="ghost" onClick={() => setExpanded(!expanded)} aria-pressed={expanded}
              aria-label={expandLabel}>
              {expanded ? <Minimize2 /> : <Maximize2 />}
            </Button>
          </Hint>
        )}
        {playgroundLink && (
          <Button size="sm" variant="outline" asChild>
            <a href={`/play#${share}`} suppressHydrationWarning>Open in playground</a>
          </Button>
        )}
      </div>
      {buildable && <Cpp built={built} source={program} open={viewCpp} onOpenChange={setViewCpp}
        restoreFocus={() => copyButton.current?.focus()} />}
      {setup && (
        <details className="border-b px-3 py-2 text-xs">
          <summary className="cursor-pointer text-muted-foreground">Setup ({setup.split('\n').length} lines)</summary>
          <pre tabIndex={0} className="mt-2 overflow-x-auto font-mono">{setup}</pre>
        </details>
      )}
      {cases ? (
        <PlaygroundSplit editor={editor} fill={expanded}>
          <div className="flex h-full flex-col">
            <div role="group" aria-label="Playground tools" className="flex items-center gap-1 border-b px-2 py-1">
              {(['Tests', 'Stress', 'Debug'] as const).map(name =>
                <Button size="sm" key={name} variant={panel.panel === name ? 'secondary' : 'ghost'}
                  aria-pressed={panel.panel === name} disabled={unavailable && name !== 'Tests'}
                  onClick={() => {
                    if (name === 'Stress') setOpenedStress(true);
                    panel.select(name);
                    if (name === 'Debug' && panel.panel !== 'Debug') {
                      // Comparing the brute and solution shouldn't replace a
                      // Stress recording with whichever test happens to be selected.
                      if (panel.panel === 'Stress' && stressInput !== undefined) return;
                      setStressInput(undefined);
                      // Merely visiting Tests keeps the current event. Picking
                      // another case starts a new recording when Debug opens.
                      if (recording?.selectedCase !== caseNumber || (recording.number !== undefined && recording.input !== selectedInput)) record(selectedInput, caseNumber);
                    }
                  }}>{name}</Button>)}
              {panel.panel === 'Tests' && <CaseSummary samples={samples} />}
            </div>
            <div className="min-h-0 flex-1" hidden={panel.panel !== 'Tests'}>
              <SamplePanel samples={samples} building={compilerPending || built.kind === 'building'} source={program} tools={panel}>
                <Output result={result} diff={samples.current.diff} sample pairs={samples.multi ? samples : undefined} />
              </SamplePanel>
            </div>
            {(panel.panel === 'Debug' || recording) && <div className="min-h-0 flex-1" hidden={panel.panel !== 'Debug'}>
              <DebugPanel key={recording?.id} recording={recording} error={debugError} source={program} input={stressInput ?? selectedInput}
                number={stressInput === undefined ? caseNumber : undefined} tools={panel} record={record} highlight={highlight} />
            </div>}
            {openedStress && <div className="min-h-0 flex-1" hidden={panel.panel !== 'Stress'}>
              <StressPanel solution={program} navigate={(pos, insert) => navigate.current?.(pos, insert)} tools={panel}
                debug={input => {
                  panel.select('Debug');
                  record(input);
                }}
                full={samples.cases.length >= MAX_CASES}
                existing={input => samples.cases.findIndex(item => item.input === input)}
                add={sample => {
                  const existing = samples.cases.findIndex(item => item.input === sample.input);
                  if (existing >= 0) samples.select(existing);
                  else samples.add(sample);
                  panel.select('Tests');
                }} />
            </div>}
          </div>
        </PlaygroundSplit>
      ) : editor}
      {compact && initialStdin && (
        <details className="border-b px-3 py-2 text-xs">
          <summary className="cursor-pointer text-muted-foreground">Input ({stdin.trimEnd().split('\n').length} lines)</summary>
          <Textarea value={stdin} onChange={(e) => setStdin(e.target.value)} className="mt-2 min-h-16 font-mono text-xs" spellCheck={false} />
        </details>
      )}
      {cases ? null : compact ? (
        result.kind !== 'idle' && (
          <div className="px-3 py-2 text-xs">
            <Output result={result} />
          </div>
        )
      ) : (
        <div className="grid gap-3 p-3 sm:grid-cols-2">
          <label className="flex min-w-0 flex-col gap-1 text-xs text-muted-foreground">
            Input
            <Textarea value={stdin} onChange={(e) => setStdin(e.target.value)} className="min-h-16 flex-1 font-mono text-xs text-foreground" spellCheck={false} />
          </label>
          <div className="flex min-w-0 flex-col gap-1 text-xs text-muted-foreground">
            Output
            <Output result={result} />
          </div>
        </div>
      )}
      {caption && <p className="border-t px-3 py-2 text-sm text-muted-foreground">{caption}</p>}
    </div>
  );
}

export function reportOutput(result: Result) {
  if (result.kind === 'error') return result.message;
  if (result.kind !== 'output') return;
  if (result.diagnostics.length) return formatDiagnostics(result.diagnostics);
  return [result.stdout, result.stderr].filter(Boolean).join('\n');
}

const debugColor = 'text-blue-800 dark:text-blue-300';

type PairSelection = Pick<Samples, 'multi' | 'test' | 'selectTest'>;

function Answer({ result, diff, pairs }: { result: Ran; diff?: Difference | null; pairs?: PairSelection }) {
  const { text, logs } = result.transcript ?? { text: result.stdout, logs: [] };
  const bands = outputBands(pairs?.multi, logs);
  const render = (from: number, to: number) => {
    if (!bands.length) return text.slice(from, to);
    const parts = [];
    let pos = from;
    for (const { start, end, test, debug } of bands) {
      if (start >= to) break;
      if (end <= from) continue;
      if (pos < start) parts.push(text.slice(pos, start));
      const a = Math.max(start, from), b = Math.min(end, to);
      const index = pairs && test;
      parts.push(<span key={start} data-test-index={index} data-selected={pairs && index === pairs.test}
        className={cn(debug && debugColor, pairs && index !== undefined && bandStyle(index, pairs.test, wholeLines(text, a, b)))}>
        {text.slice(a, b)}
      </span>);
      pos = end;
    }
    if (pos < to) parts.push(text.slice(pos, to));
    return parts;
  };
  if (!diff) return render(0, text.length);
  // The judge's offset excludes logs. Shift the marker, never the comparison.
  let at = diff.offset;
  for (const log of logs) {
    if (log.start > at) break;
    at += log.end - log.start;
  }
  const mismatch = bands.find(band => band.start <= at && at < band.end)?.test;
  const start = at ? text.lastIndexOf('\n', at - 1) + 1 : 0;
  const newline = text.indexOf('\n', at);
  const end = newline < 0 ? text.length : newline + 1;
  const after = Math.min(end, at + (diff.actual?.length ?? 0));
  return <>{render(0, start)}<span data-test-index={pairs && mismatch} className="-mx-3 block bg-destructive/15 px-3 inset-shadow-[3px_0_var(--destructive)] data-hovered:bg-destructive/25">
    {render(start, at)}<mark className="rounded-sm bg-red-700 font-bold text-white dark:bg-red-300 dark:text-red-950">{diff.actual ? text.slice(at, after) : '∅'}</mark>{render(after, end)}
  </span>{render(end, text.length)}</>;
}

export function Output({ result, diff, empty, sample, pairs }: { result: Result; pairs?: PairSelection; diff?: Difference | null; empty?: string; sample?: boolean }) {
  const box = cn('min-h-16 max-h-64 overflow-auto rounded-md bg-muted p-3 whitespace-pre-wrap break-all',
    sample ? sampleText : 'font-mono text-xs');
  if (result.kind === 'idle') return <pre className={cn(box, 'text-muted-foreground')}>Press Run (<Shortcut combo="Mod+Enter" />).</pre>;
  if (result.kind === 'running') return <pre className={cn(box, 'text-muted-foreground')} role="status" aria-busy="true">{!sample && <CompilerPhase phase={result.phase} />}</pre>;
  if (result.kind === 'error') return <pre className={cn(box, 'text-destructive')} role="status">{result.message}</pre>;
  const errors = result.diagnostics.length ? formatDiagnostics(result.diagnostics) : result.transcript?.remainder ?? result.stderr;
  const text = result.transcript?.text ?? result.stdout;
  return (
    <pre tabIndex={0} className={box} role="status" onClick={event => {
      const index = (event.target as HTMLElement).closest<HTMLElement>('[data-test-index]')?.dataset.testIndex;
      if (index !== undefined && window.getSelection()?.isCollapsed) pairs?.selectTest(Number(index));
    }}>
      {diff || text ? <Answer result={result} diff={diff} pairs={pairs} /> : !errors && (empty ?? (sample && <em className="text-muted-foreground">No output</em>))}
      {errors && <span className={result.ok ? debugColor : 'text-destructive'}>
        {text && !text.endsWith('\n') && '\n'}{result.ok ? errors : <DiagnosticText text={errors} />}
      </span>}
    </pre>
  );
}

const kb = (bytes: number) => `${(bytes / 1024).toFixed(1)} KB`;

function sizeVerdict({ fit, bytes, limit, judge }: Extract<BuildResult, { kind: 'built' }>) {
  const on = judge.name === 'generic' ? '' : ` on ${judge.title}`;
  return fit === 'over'
    ? `${kb(bytes)}, over the ${kb(limit)} source limit${on}; the judge may refuse it.`
    : `${kb(bytes)} of the ${kb(limit)} source limit${on}.`;
}

function Cpp({ built, source, open, onOpenChange, restoreFocus }: {
  built: Built; source: string; open: boolean; onOpenChange: (value: boolean) => void; restoreFocus: () => void;
}) {
  const line = 'border-b px-3 py-2 text-xs';
  if (built.kind === 'idle') return null;
  if (built.kind === 'building') return <span className="sr-only" role="status"><CompilerStatus phase={built.phase} /></span>;
  const stale = built.source !== source;
  if (stale && built.kind !== 'built') return null;
  if (built.kind === 'error') return <p className={cn(line, 'text-destructive')} role="status">{built.message}</p>;
  if (built.kind === 'diagnostics')
    return <pre tabIndex={0} className={cn(line, 'max-h-48 overflow-auto whitespace-pre-wrap break-words font-mono text-destructive')} role="status">
      {'Not built:\n'}<DiagnosticText text={formatDiagnostics(built.diagnostics)} />
    </pre>;
  return (
    <>
      {built.fit !== 'fits' && !stale && <p role="status" className={cn(line,
        built.fit === 'over' ? 'text-destructive' : 'text-amber-800 dark:text-amber-400')}>{sizeVerdict(built)}</p>}
      <Dialog.Root open={open} onOpenChange={onOpenChange}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
          <Dialog.Content className="fixed left-1/2 top-1/2 z-50 flex h-[80dvh] w-[min(56rem,94vw)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-xl border bg-popover p-4 text-popover-foreground shadow-lg"
            onCloseAutoFocus={e => { e.preventDefault(); restoreFocus(); }}>
            <Dialog.Title className="font-semibold">Generated C++</Dialog.Title>
            <Dialog.Description className="text-sm text-muted-foreground">
              {!built.copied && 'Clipboard unavailable. Copy the selected code. '}
              {sizeVerdict(built)}
              {stale && ' Your source has changed since this build.'}
            </Dialog.Description>
            <textarea readOnly aria-label="Generated C++" wrap="off" value={built.cpp}
              className="min-h-0 flex-1 resize-none rounded bg-muted p-3 font-mono text-base sm:text-xs"
              onFocus={e => { if (!built.copied) e.currentTarget.select(); }} />
            <Dialog.Close asChild><Button size="sm" className="self-end">Done</Button></Dialog.Close>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}

export function encodeShare(source: string, stdin: string, cases?: Sample[]): string {
  const bytes = new TextEncoder().encode(JSON.stringify({ v: 1, src: source, in: stdin, cases }));
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return `c=${btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')}`;
}

export function decodeShare(hash: string): { src: string; in: string; cases?: Sample[] } | null {
  const m = /(?:^#?|&)c=([^&]+)/.exec(hash);
  if (!m) return null;
  try {
    const bin = atob(m[1].replace(/-/g, '+').replace(/_/g, '/'));
    const data = JSON.parse(new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0))));
    const cases = data.cases === undefined ? undefined : parseCases(data.cases);
    if (cases === null || typeof data.src !== 'string' || typeof (data.in ?? '') !== 'string') return null;
    return { src: data.src, in: data.in ?? '', cases };
  } catch {
    return null;
  }
}

function ShareMenu({ source, stdin, cases }: { source: string; stdin: string; cases?: Sample[] }) {
  const [busy, setBusy] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const [manual, setManual] = useState('');
  const fullLink = () => `${location.origin}/play#${encodeShare(source, stdin, cases)}`;
  const copy = async (url: string, kind: 'full' | 'short' | 'fallback', id?: string | number) => {
    try {
      await navigator.clipboard.writeText(url);
      if (kind === 'fallback') {
        toast.warning('Short link unavailable', { id, description: 'Copied the full link instead.' });
      } else {
        toast.success(kind === 'short' ? 'Short link copied' : 'Link copied', { id });
      }
    } catch {
      if (id !== undefined) toast.dismiss(id);
      setManual(url);
    }
  };
  const short = async () => {
    setBusy(true);
    const id = toast.loading('Creating short link…');
    try {
      const r = await fetch('/api/share', {
        method: 'POST',
        signal: AbortSignal.timeout(10000),
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ src: source, in: stdin, cases, version: compilerVersion.replace(/^cpl /, '') }),
      });
      if (!r.ok) throw new Error(r.statusText);
      const { url } = await r.json();
      const link = new URL(url, location.origin);
      if (link.origin !== location.origin || !link.pathname.startsWith('/p/')) throw new Error('Invalid link');
      await copy(link.href, 'short', id);
    } catch {
      // The full link needs no service (site/R17).
      await copy(fullLink(), 'fallback', id);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Dialog.Root open={!!manual} onOpenChange={(open) => { if (!open) setManual(''); }}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
          <Dialog.Content className="fixed left-1/2 top-1/2 z-50 grid w-[min(24rem,92vw)] -translate-x-1/2 -translate-y-1/2 gap-3 rounded-xl border bg-popover p-4 text-popover-foreground shadow-lg"
            onCloseAutoFocus={(e) => { e.preventDefault(); trigger.current?.focus(); }}>
            <Dialog.Title className="font-semibold">Copy link manually</Dialog.Title>
            <Dialog.Description className="text-sm text-muted-foreground">
              Clipboard unavailable. Copy the selected {manual.includes('/play#') ? 'full' : 'short'} link.
            </Dialog.Description>
            <input aria-label="Share link" className="min-w-0 rounded border p-2 text-base sm:text-sm"
              readOnly value={manual} onFocus={(e) => e.currentTarget.select()} />
            <Dialog.Close asChild><Button className="justify-self-end" size="sm">Done</Button></Dialog.Close>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button ref={trigger} size="sm" variant="outline" className="max-sm:w-8" title="Share">
            <Share2 /><span className="max-sm:sr-only">Share</span>
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem disabled={busy} className="flex-col items-start gap-0.5" onSelect={() => copy(fullLink(), 'full')}>
            Copy link
            <span className="text-xs text-muted-foreground">Code and tests stay in the URL.</span>
          </DropdownMenuItem>
          <DropdownMenuItem disabled={busy} className="flex-col items-start gap-0.5" onSelect={short}>
            Copy short link
            <span className="text-xs text-muted-foreground">Uploads code and tests to cp-lang.org.</span>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}
