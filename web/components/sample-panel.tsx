'use client';

import { Check, Loader2, Play, Plus, Trash2, X } from 'lucide-react';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { CompilerStatus } from './compiler-status';
import { Hint } from '@/components/hint';
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from '@/components/ui/resizable';
import { Textarea } from '@/components/ui/textarea';
import type { Samples } from '@/components/use-samples';
import { MAX_CASES } from '@/lib/cases';
import { cn } from '@/lib/utils';
import { InputBands, inputTest, revealTest, useTestHover } from './test-bands';
import { TestPairs } from './test-pairs';
import { inputBands } from '@/lib/multitest';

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
  const { multi, test, selectTest } = samples;
  const { panel, label } = useTestHover(multi);
  useEffect(() => {
    const pane = output.current?.querySelector('pre');
    if (multi && pane) revealTest(pane, test);
  }, [multi, test]);
  useEffect(() => { setConfirm(false); }, [active]);
  useEffect(() => {
    if (running === null && current.result && current.status !== 'Stale') {
      const target = output.current;
      (target?.querySelector('mark') ?? target)?.scrollIntoView({ block: 'nearest' });
    }
  }, [running, current.result]);
  return (
    <section ref={panel} aria-label="Tests" className="flex h-full flex-col text-xs">
      <span hidden aria-hidden="true" ref={label} className="pointer-events-none fixed z-50 rounded-md bg-foreground px-2 py-1 text-xs tabular-nums text-background" />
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
        <div className="relative -mt-1">
          <Textarea ref={input} id="sample-input" className={cn(inputStyle, 'relative z-1 mt-0')} placeholder="Standard input"
            spellCheck={false} value={sample.input} onChange={(e) => samples.edit({ ...sample, input: e.target.value })}
            onClick={event => {
              const field = event.currentTarget;
              if (!multi || field.selectionStart !== field.selectionEnd) return;
              const index = inputTest(field, event.clientX, event.clientY);
              if (index != null) selectTest(Number(index));
            }}
            onSelect={event => {
              if (!multi || event.currentTarget.selectionStart !== event.currentTarget.selectionEnd) return;
              const pos = event.currentTarget.selectionStart;
              const index = inputBands(sample.input, multi).findIndex(({ start, end }) =>
                pos >= start && (pos < end || pos === end && end === sample.input.length));
              if (index >= 0 && index !== test) selectTest(index);
            }} />
          {multi && <InputBands field={input} batch={multi} test={test} value={sample.input} typography={sampleText} />}
        </div>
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
            <span aria-live="polite" aria-atomic="true">
              {current.status === 'Stale' ? <span className="text-muted-foreground">Changed · run again</span> :
                current.status === 'Done' ? <span className="sr-only">Finished without an expected output</span> :
                current.status !== 'Idle' && <Badge variant="ghost" className={current.status === 'Pass'
                  ? 'bg-green-500/10 text-green-800 dark:text-green-300' : 'bg-destructive/10 text-red-800 dark:text-red-300'}>
                  {current.status}
                </Badge>}
            </span>
            {current.ms !== undefined && <span className="ml-auto tabular-nums text-muted-foreground"
              title="Browser time, including compilation and loading">{Math.round(current.ms)} ms</span>}
          </div>
          {diff && <p className="break-all rounded-md bg-destructive/10 px-3 py-2">
            Token {diff.number}: expected <code>{diff.expected ?? 'end of output'}</code>, got <code>{diff.actual ?? 'end of output'}</code>
          </p>}
          {multi && !multi.iterations[test].output && <p className="text-muted-foreground">Test {test + 1} printed nothing.</p>}
          {children}
          {samples.multi && <TestPairs key={active} samples={samples} batch={samples.multi} building={building} />}
        </div>
      </div>
    </section>
  );
}
