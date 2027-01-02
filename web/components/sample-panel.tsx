'use client';

import { Check, Loader2, Play, Plus, Trash2, X } from 'lucide-react';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { CompilerStatus } from './compiler-status';
import { Hint } from '@/components/hint';
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from '@/components/ui/resizable';
import { Textarea } from '@/components/ui/textarea';
import type { Samples } from '@/components/use-samples';
import { MAX_CASES } from '@/lib/cases';
import { cn } from '@/lib/utils';
import type { Multitest } from '@/lib/multitest';

const sizeKey = 'cp-play-editor-width';

function savedWidth() {
  try {
    const width = Number(localStorage.getItem(sizeKey));
    if (width >= 35 && width <= 70) return width;
  } catch {
    // A private window can block storage.
  }
  return 60;
}

const workspaceHeight = 'h-[max(40rem,calc(100dvh-14rem))] lg:h-[max(26rem,calc(100dvh-15rem))]';

export function PlaygroundPlaceholder() {
  return (
    <div role="status" className="rounded-xl border bg-card shadow-sm">
      <span className="sr-only">Loading editor…</span>
      <div aria-hidden="true" className="motion-safe:animate-pulse">
        <div className="flex gap-2 border-b p-2 sm:px-3">
          <div className="h-8 w-16 rounded-md bg-muted" />
          <div className="h-8 w-24 rounded-md bg-muted" />
        </div>
        <div className={cn(workspaceHeight, 'grid grid-rows-[36%_1fr] lg:grid-cols-[60%_1fr] lg:grid-rows-1')}>
          <div className="space-y-3 p-4">
            <div className="h-3 w-2/3 rounded bg-muted" />
            <div className="h-3 w-1/2 rounded bg-muted" />
            <div className="h-3 w-1/3 rounded bg-muted" />
          </div>
          <div className="space-y-4 border-t p-4 lg:border-s lg:border-t-0">
            <div className="h-4 w-16 rounded bg-muted" />
            <div className="h-16 rounded-md bg-muted" />
          </div>
        </div>
      </div>
    </div>
  );
}

export function PlaygroundSplit({ editor, children, fill = false }: { editor: ReactNode; children: ReactNode; fill?: boolean }) {
  const [wide, setWide] = useState(() => matchMedia('(min-width: 64rem)').matches);
  const [width] = useState(savedWidth);
  useEffect(() => {
    const query = matchMedia('(min-width: 64rem)');
    const update = () => setWide(query.matches);
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  }, []);
  return (
    <div className={fill ? 'min-h-0 flex-1' : workspaceHeight}>
      <ResizablePanelGroup orientation={wide ? 'horizontal' : 'vertical'}
        onLayoutChanged={(layout, meta) => {
          if (!wide || !meta.isUserInteraction) return;
          try { localStorage.setItem(sizeKey, String(layout.source)); } catch { /* Layout still works. */ }
        }}>
        <ResizablePanel id="source" defaultSize={wide ? `${width}%` : '36%'} minSize="35%">{editor}</ResizablePanel>
        <ResizableHandle withHandle aria-label="Resize editor and tests" />
        <ResizablePanel id="tests" minSize="30%">{children}</ResizablePanel>
      </ResizablePanelGroup>
    </div>
  );
}

export const sampleText = 'font-mono text-base md:text-xs';
const inputStyle = cn('mt-1 max-h-36 min-h-16 resize-y text-foreground', sampleText);

export function SamplePanel({ samples, children, building }: { samples: Samples; children: ReactNode; building: boolean }) {
  const { active, cases, results, running, current } = samples;
  const sample = cases[active];
  const checked = cases.filter((c) => c.expected !== undefined).length;
  const passed = results.filter((r) => r.status === 'Pass').length;
  const diff = current.diff;
  const input = useRef<HTMLTextAreaElement>(null);
  const output = useRef<HTMLDivElement>(null);
  const [confirm, setConfirm] = useState(false);
  useEffect(() => { setConfirm(false); }, [active]);
  useEffect(() => {
    if (running === null && current.result && current.status !== 'Stale') {
      const target = output.current;
      (target?.querySelector('mark') ?? target)?.scrollIntoView({ block: 'nearest' });
    }
  }, [running, current.result]);
  return (
    <section aria-label="Tests" className="flex h-full flex-col text-xs">
      <div className="flex flex-wrap items-center gap-2 border-b px-3 py-2">
        <h2 className="text-sm font-semibold">Cases</h2>
        <span aria-live="polite" className="text-muted-foreground">
          {running !== null ? <CompilerStatus phase={samples.phase} number={cases.length > 1 ? running + 1 : undefined} /> : checked ? `${passed} of ${checked} passed` : null}
        </span>
        <Button variant="ghost" size="xs" className="ml-auto" disabled={running !== null || cases.length >= MAX_CASES}
          onClick={() => { samples.add(); input.current?.focus(); }}><Plus /> {cases.length >= MAX_CASES ? 'Case limit reached' : 'Add case'}</Button>
      </div>
      <div tabIndex={0} className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto p-3">
        <div className="flex flex-wrap gap-1" role="group" aria-label="Select case">
          {results.map(({ status }, i) => (
            <Button key={i} size="xs" variant={active === i ? 'secondary' : 'ghost'}
              aria-pressed={active === i} aria-label={`Case ${i + 1}: ${running === i ? 'Running' : status}`}
              className={cn(active === i && 'ring-1 ring-border', status === 'Stale' && 'text-muted-foreground')}
              onClick={() => samples.select(i)}>
              {running === i ? <Loader2 className="animate-spin" /> :
                status === 'Pass' ? <Check className="text-green-700 dark:text-green-400" /> :
                status === 'Fail' || status === 'Error' ? <X className="text-destructive" /> : null}
              Case {i + 1}
            </Button>
          ))}
        </div>
        <div className="flex items-center gap-1">
          <label htmlFor="sample-input" className="mr-auto font-medium">Input</label>
          {cases.length > 1 && <>
            <Hint label="Test this case" shortcut="Mod+Shift+Enter">
              <Button size="xs" variant="ghost" disabled={running !== null || building}
                onClick={() => samples.execute(active)}><Play /> Test this case</Button>
            </Hint>
            <Button size="xs" variant="ghost" disabled={running !== null} aria-label={confirm ? 'Confirm removal' : 'Remove case'}
              onClick={() => {
                if (!confirm && (sample.input || sample.expected !== undefined)) return setConfirm(true);
                setConfirm(false);
                samples.remove();
              }} onBlur={() => setConfirm(false)}>
              {confirm ? 'Remove?' : <Trash2 />}
            </Button>
          </>}
        </div>
        <Textarea ref={input} id="sample-input" className={cn(inputStyle, '-mt-2')} placeholder="Standard input"
          spellCheck={false} value={sample.input} onChange={(e) => samples.edit({ ...sample, input: e.target.value })} />
        <div>
          <div className="flex items-center justify-between gap-2">
            <label htmlFor="sample-expected" className="font-medium">Expected output</label>
            {!sample.expected && <label className="flex items-center gap-1 text-muted-foreground">
              <input type="checkbox" checked={sample.expected === ''}
                onChange={(e) => samples.edit({ ...sample, expected: e.target.checked ? '' : undefined })} />
              Expect empty
            </label>}
          </div>
          <Textarea id="sample-expected" className={inputStyle} placeholder="Optional · compare by token"
            spellCheck={false} value={sample.expected ?? ''}
            onChange={(e) => samples.edit({ ...sample, expected: e.target.value || undefined })} />
        </div>
        <div ref={output} className="space-y-1">
          <div className="flex items-baseline gap-2">
            <h3 className="font-medium">Output</h3>
            <span aria-live="polite" className={cn('font-medium', current.status === 'Pass' && 'text-green-700 dark:text-green-400',
              (current.status === 'Fail' || current.status === 'Error') && 'text-destructive')}>
              {current.status === 'Stale' ? 'Changed · run again' : current.status !== 'Idle' && current.status}
            </span>
            {current.ms !== undefined && <span className="ml-auto tabular-nums text-muted-foreground"
              title="Browser time, including compilation and loading">{Math.round(current.ms)} ms</span>}
          </div>
          {diff && <p className="break-all rounded-md bg-destructive/10 px-3 py-2">
            Token {diff.number}: expected <code>{diff.expected ?? 'end of output'}</code>, got <code>{diff.actual ?? 'end of output'}</code>
          </p>}
          {children}
          {samples.multi && <TestPairs key={active} samples={samples} batch={samples.multi} building={building} />}
        </div>
      </div>
    </section>
  );
}

const pageSize = 50;

function TestPairs({ samples, batch, building }: { samples: Samples; batch: Multitest; building: boolean }) {
  const { iterations, prefix } = batch;
  const offset = samples.current.diff?.offset;
  const mismatch = offset === undefined ? -1 : iterations.findIndex(
    item => item.outputStart <= offset && offset < item.outputStart + item.output.length,
  );
  const [selected, select] = useState(Math.max(0, mismatch));
  const index = Math.min(selected, iterations.length - 1);
  const start = Math.floor(index / pageSize) * pageSize;
  const item = iterations[index];
  const atLimit = samples.cases.length >= MAX_CASES;
  return (
    <section aria-label="Multitest" className="mt-3 space-y-1">
      <div className="flex flex-wrap items-center gap-1">
        <h4 className="mr-auto font-medium">Test {index + 1} of {iterations.length}{iterations.length === 4096 && '+'}</h4>
        <Button variant="outline" size="xs" disabled={building || samples.running !== null || !item.complete || prefix === undefined || atLimit}
          onClick={() => samples.extract(item)}>{atLimit ? 'Case limit reached' : 'Extract as case'}</Button>
      </div>
      {!item.complete && <p className="text-muted-foreground">Stopped mid-test. Only the input read so far is shown.</p>}
      {prefix === undefined && <p className="text-muted-foreground">Could not identify the test count safely.</p>}
      <div tabIndex={0} className="max-h-64 overflow-auto rounded-md border" role="group" aria-label="Matched input and output">
        <div className="sticky top-0 grid grid-cols-[3em_1fr_1fr] bg-card p-2 text-muted-foreground">
          <span>#</span><span>Input</span><span>Output</span>
        </div>
        {iterations.slice(start, start + pageSize).map((part, row) => {
          const i = row + start;
          return (
            <button key={i} type="button" aria-pressed={index === i} aria-label={`Test ${i + 1}: ${part.complete ? 'select' : 'incomplete'}`}
              onClick={() => select(i)}
              className={cn('grid w-full grid-cols-[3em_minmax(0,1fr)_minmax(0,1fr)] border-t p-2 text-left hover:bg-accent focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring aria-pressed:bg-primary/10',
                i === mismatch && 'text-destructive')}>
              <span className="tabular-nums">{i + 1}{i === mismatch && ' !'}</span>
              <span className={cn(sampleText, 'whitespace-pre-wrap break-all pr-2')}>{part.input || 'No input'}</span>
              <span className={cn(sampleText, 'whitespace-pre-wrap break-all')}>{part.output || <em className="text-muted-foreground">No output</em>}</span>
            </button>
          );
        })}
      </div>
      {iterations.length > pageSize && <div className="flex justify-between">
        <Button variant="ghost" size="xs" disabled={!start} onClick={() => select(start - pageSize)}>Previous tests</Button>
        <Button variant="ghost" size="xs" disabled={start + pageSize >= iterations.length} onClick={() => select(start + pageSize)}>Next tests</Button>
      </div>}
    </section>
  );
}
