'use client';

import { Check, CircleAlert, Loader2, Play, Plus, X } from 'lucide-react';
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog } from 'radix-ui';
import { CompilerPhase } from './compiler-status';
import { Hint } from '@/components/hint';
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from '@/components/ui/resizable';
import { Textarea } from '@/components/ui/textarea';
import type { Samples } from '@/components/use-samples';
import { MAX_CASES } from '@/lib/cases';
import { cn } from '@/lib/utils';
import { HoverNumber, InputBands, inputTest, revealTest, useTestHover } from './test-bands';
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

export function CaseSummary({ samples }: { samples: Samples }) {
  const { cases, results, busy, running, phase } = samples;
  const checked = cases.filter((c) => c.expected !== undefined).length;
  const passed = results.filter((r) => r.status === 'Pass').length;
  return <span aria-live="polite" className="ml-auto min-w-0 truncate pr-1 text-xs text-muted-foreground">
    {busy && running !== null ? <CompilerPhase phase={phase} number={cases.length > 1 ? running + 1 : undefined} />
      : checked ? `${passed} of ${checked} passed` : null}
  </span>;
}

function CaseStrip({ samples, building, focusInput }: { samples: Samples; building: boolean; focusInput: () => void }) {
  const { cases, active, results, running, busy } = samples;
  const selected = useRef<HTMLDivElement>(null);
  const [confirm, setConfirm] = useState(false);
  const multiple = cases.length > 1;
  const full = cases.length >= MAX_CASES;
  useLayoutEffect(() => {
    const tab = selected.current;
    const strip = tab?.parentElement;
    if (!tab || !strip) return;
    const reveal = () => {
      const bounds = strip.getBoundingClientRect();
      const rect = tab.getBoundingClientRect();
      if (rect.left < bounds.left) strip.scrollLeft -= Math.ceil(bounds.left - rect.left);
      else if (rect.right > bounds.right) strip.scrollLeft += Math.ceil(rect.right - bounds.right);
    };
    reveal();
    const observer = new ResizeObserver(reveal);
    observer.observe(strip);
    observer.observe(tab);
    return () => observer.disconnect();
  }, [active, cases.length]);
  function remove() {
    samples.remove();
    focusInput();
  }
  return <div className="flex shrink-0 items-center gap-1 border-b px-2 py-1.5">
    <div role="group" aria-label="Select case" tabIndex={0} className="relative flex min-w-0 gap-1 overflow-x-auto [scrollbar-width:thin]">
      {results.map(({ status }, i) => (
        <div key={i} ref={active === i ? selected : undefined}
          className={cn('flex shrink-0 items-center rounded-md', active === i && 'bg-secondary text-secondary-foreground inset-ring inset-ring-border')}>
          <Button size="xs" variant="ghost" aria-pressed={active === i} aria-label={`Case ${i + 1}: ${running === i ? 'Running' : status}`}
            className={cn('h-7 gap-1.5 px-3 transition-colors focus-visible:ring-inset', active === i ? 'hover:bg-transparent dark:hover:bg-transparent' : 'text-muted-foreground',
              multiple && (active === i ? 'pr-0.5' : 'px-5'))}
            onClick={() => samples.select(i)}>
            <span className="grid size-3 place-items-center empty:hidden">
              {busy && running === i ? <Loader2 className="animate-spin" /> :
                status === 'Pass' ? <Check className="text-green-700 dark:text-green-400" /> :
                status === 'Fail' || status === 'Error' ? <CircleAlert className="text-destructive" /> :
                status === 'Stale' ? <span className="size-1.5 rounded-full bg-muted-foreground" /> : null}
            </span>
            Case {i + 1}
          </Button>
          {multiple && active === i && <Hint label={`Remove case ${i + 1}`}>
            <Button variant="ghost" size="icon-xs" aria-label="Remove case" disabled={running !== null}
              className="mr-0.5 text-muted-foreground hover:bg-destructive/10 hover:text-destructive focus-visible:ring-inset dark:hover:bg-destructive/10"
              onClick={() => cases[i].input || cases[i].expected !== undefined ? setConfirm(true) : remove()}><X /></Button>
          </Hint>}
        </div>
      ))}
    </div>
    <Hint label={full ? 'Case limit reached' : 'Add case'}>
      <Button variant="ghost" size="icon-sm" className="size-7 text-muted-foreground" aria-label="Add case" disabled={running !== null || full}
        onClick={() => { samples.add(); focusInput(); }}><Plus /></Button>
    </Hint>
    {multiple && <Hint label={`Run case ${active + 1}`} shortcut="Mod+Shift+Enter">
      <Button size="xs" variant="outline" className="ml-auto h-7" disabled={running !== null || building}
        onClick={() => samples.execute(active)}><Play /> Run case {active + 1}</Button>
    </Hint>}
    <Dialog.Root open={confirm} onOpenChange={setConfirm}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
        <Dialog.Content onCloseAutoFocus={event => {
          event.preventDefault();
          selected.current?.querySelector('button')?.focus({ preventScroll: true });
        }} className="fixed left-1/2 top-1/2 z-50 grid w-[min(24rem,92vw)] -translate-x-1/2 -translate-y-1/2 gap-3 rounded-xl border bg-popover p-4 text-popover-foreground shadow-lg">
          <Dialog.Title className="font-semibold">Remove case {active + 1}?</Dialog.Title>
          <Dialog.Description className="text-sm text-muted-foreground">This deletes its input, expected output and run result.</Dialog.Description>
          <div className="flex justify-end gap-2">
            <Dialog.Close asChild><Button variant="outline">Cancel</Button></Dialog.Close>
            <Button variant="destructive" aria-label="Confirm removal" onClick={() => { setConfirm(false); samples.remove(); }}>Remove case</Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  </div>;
}

export function SamplePanel({ samples, children, building }: { samples: Samples; children: ReactNode; building: boolean }) {
  const { active, cases, running, current } = samples;
  const sample = cases[active];
  const diff = current.diff;
  const input = useRef<HTMLTextAreaElement>(null);
  const output = useRef<HTMLDivElement>(null);
  const { multi, test, selectTest } = samples;
  const panel = useTestHover(multi);
  useEffect(() => {
    const pane = output.current?.querySelector('pre');
    if (multi && pane) revealTest(pane, test);
  }, [multi, test]);
  const previous = useRef(current);
  useEffect(() => {
    if (running !== null) return;
    const last = previous.current;
    previous.current = current;
    if (last.result !== current.result && last.status !== current.status && current.result && current.status !== 'Stale') {
      const target = output.current;
      (target?.querySelector('mark') ?? target)?.scrollIntoView({ block: 'nearest' });
    }
  }, [running, current]);
  return (
    <section ref={panel} aria-label="Tests" className="flex h-full flex-col text-xs">
      <CaseStrip samples={samples} building={building} focusInput={() => input.current?.focus()} />
      <div tabIndex={0} className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto p-3">
        <div className="flex items-center gap-1">
          <label htmlFor="sample-input" className="mr-auto font-medium">Input</label>
          {multi && <HoverNumber />}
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
          <div className="flex flex-wrap items-baseline gap-2">
            <h3 className="font-medium">Output</h3>
            {current.ms !== undefined && <span className="whitespace-nowrap tabular-nums text-muted-foreground"
              title="Browser time, including compilation and loading">{Math.round(current.ms)} ms</span>}
            <span aria-live="polite" aria-atomic="true" className="mr-auto">
              {current.status === 'Stale' ? <span className="text-muted-foreground">Changed · run again</span> :
                current.status === 'Done' ? <span className="sr-only">Finished without an expected output</span> :
                current.status !== 'Idle' && <Badge variant="ghost" className={current.status === 'Pass'
                  ? 'bg-green-500/10 text-green-800 dark:text-green-300' : 'bg-destructive/10 text-red-800 dark:text-red-300'}>
                  {current.status}
                </Badge>}
            </span>
            {multi && <HoverNumber />}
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
