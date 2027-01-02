'use client';

import { EditorTextarea } from '@/components/ui/editor-input';
import { AlignLeft, Bug, Code, Copy, Ellipsis, Loader2, Maximize2, Minimize2, Play, RotateCcw, Square } from 'lucide-react';
import dynamic from 'next/dynamic';
import { Cpp, useCopyCpp } from './copy-cpp';
import { Output, reportOutput } from './run-output';
import { ShareMenu } from './share-menu';
import { encodeShare } from '@/lib/share';
import type { Recording } from './debug-panel';
import { usePlayTools } from './use-play-tools';
import { useEffect, useMemo, useRef, useState } from 'react';
import { CodeEditor } from '@/components/editor/code-editor';
import { SettingsButton } from '@/components/editor/settings';
import { CaseSummary, PlaygroundSplit, SamplePanel } from '@/components/sample-panel';
import { useSamples } from '@/components/use-samples';
import { type Status, StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/hint';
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
import { MAX_CASES, type Sample } from '@/lib/cases';
import { compilerVersion, RUN_MS, run as runProgram, formatDiagnostics } from '@/lib/cpl';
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

  const { built, viewCpp, setViewCpp, copyButton, copyCpp } = useCopyCpp(program);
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
        cases && 'max-sm:gap-0.5 max-sm:px-1 max-sm:[&>button]:px-1 max-sm:[&>button[aria-label]]:w-8 max-sm:[&>button]:h-9')}>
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
            <div role="group" aria-label="Playground tools" className="flex items-center gap-1 border-b bg-muted/40 px-2 py-1">
              {(['Tests', 'Stress', 'Debug'] as const).map(name =>
                <Button size="sm" key={name} variant="segment" className="px-2 text-xs sm:px-3 sm:text-sm"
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
          <EditorTextarea value={stdin} onChange={(e) => setStdin(e.target.value)} className="mt-2 min-h-16 font-mono text-xs" spellCheck={false} />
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
            <EditorTextarea value={stdin} onChange={(e) => setStdin(e.target.value)} className="min-h-16 flex-1 font-mono text-xs text-foreground" spellCheck={false} />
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
