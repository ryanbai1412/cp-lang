'use client';

import { Check, ChevronDown, ChevronLeft, ChevronRight, CircleAlert, Loader2, Play, Plus, X } from 'lucide-react';
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Dialog } from 'radix-ui';
import type { PlayTools } from './use-play-tools';
import { TargetPicker, Answers } from './stress-session';
import { compare as compareInput, runBrute, type Draw } from '@/lib/stress';
import { DiagnosticText } from './diagnostic-text';
import { CompilerPhase } from './compiler-status';
import { Hint } from '@/components/hint';
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from '@/components/ui/resizable';
import { Textarea } from '@/components/ui/textarea';
import type { Samples } from '@/components/use-samples';
import { MAX_CASES } from '@/lib/cases';
import { cn } from '@/lib/utils';
import { HoverNumber, InputBands, inputTest, revealTest, sampleText, useTestHover } from './test-bands';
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

function CaseStrip({ samples, building, focusInput, hasBrute }: { hasBrute: boolean; samples: Samples; building: boolean; focusInput: () => void }) {
  const { cases, active, results, running, busy } = samples;
  const strip = useRef<HTMLDivElement>(null);
  const [confirm, setConfirm] = useState<number>();
  const [width, setWidth] = useState(0);
  const multiple = cases.length > 1;
  const full = cases.length >= MAX_CASES;
  useLayoutEffect(() => {
    const el = strip.current!;
    const observer = new ResizeObserver(() => setWidth(el.clientWidth));
    observer.observe(el);
    setWidth(el.clientWidth);
    return () => observer.disconnect();
  }, []);

  const scroller = useRef<HTMLDivElement>(null);
  const control = 28;
  const gap = 4;
  const space = width - control;
  const compact = multiple && cases.length * (88 + gap) - gap > space;
  const tabWidth = compact ? 48 : 88;
  const overflow = cases.length * (tabWidth + gap) - gap > space && multiple;

  // Scroll only the case row. Browsing other tabs leaves the selected case alone.
  function reveal(index: number) {
    const row = scroller.current!;
    const tab = row.children[index] as HTMLElement;
    const left = tab.offsetLeft;
    const right = left + tab.offsetWidth;
    if (left < row.scrollLeft) row.scrollLeft = left;
    else if (right > row.scrollLeft + row.clientWidth) row.scrollLeft = right - row.clientWidth;
  }
  useLayoutEffect(() => reveal(active), [active, width, tabWidth, overflow]);
  const label = (i: number) => `Case ${i + 1}: ${running === i ? 'Running' : results[i].status}`;
  function remove(i: number) {
    if (cases[i].input || cases[i].expected !== undefined) setConfirm(i);
    else samples.remove(i);
  }
  return <div className="@container flex shrink-0 items-center gap-1 border-b px-2">
    <div ref={strip} role="group" aria-label="Select case" className="flex h-10 min-w-0 flex-1 items-center">
      {overflow && <Button variant="ghost" size="icon-xs" className="size-7" aria-label="Previous case"
        disabled={!active} onClick={() => samples.select(active - 1)}><ChevronLeft /></Button>}
      <div ref={scroller} role="group" aria-label="Case tabs" tabIndex={overflow ? 0 : undefined}
        className="relative flex min-w-0 items-center overflow-x-auto rounded-md py-1 [scrollbar-width:none] focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
        style={{ gap }}>
        {results.map(({ status }, i) => {
          const selected = active === i;
          const canClose = multiple && running === null;
          const icon = busy && running === i ? <Loader2 className="animate-spin" /> :
            status === 'Pass' ? <Check className="text-green-700 dark:text-green-400" /> :
            status === 'Fail' || status === 'Error' ? <CircleAlert className="text-destructive" /> :
            status === 'Stale' ? <span className="size-1.5 rounded-full bg-muted-foreground" /> : null;
          const showClose = selected && !icon;
          return <div key={i} style={{ width: tabWidth }}
            className={cn('group/case relative flex h-7 shrink-0 items-center rounded-md motion-safe:transition-colors motion-safe:duration-150',
              selected ? 'bg-secondary text-secondary-foreground'
                : 'text-muted-foreground hover:bg-accent/60 hover:text-foreground')}>
            <Button size="xs" variant="ghost" aria-pressed={selected} aria-label={label(i)}
              className={cn('h-full min-w-0 flex-1 px-0 tabular-nums transition-none hover:bg-transparent focus-visible:ring-inset dark:hover:bg-transparent',
                !compact && 'pl-6', canClose && !showClose && 'pointer-coarse:after:absolute pointer-coarse:after:inset-0')}
              onClick={() => { samples.select(i); reveal(i); }}>
              {!compact && 'Case '}{i + 1}
            </Button>
            {icon && <span className={cn('pointer-events-none absolute right-0 grid size-6 place-items-center [&_svg]:size-3.5',
              canClose && 'group-hover/case:opacity-0 group-focus-within/case:opacity-0',
              canClose && selected && 'pointer-coarse:opacity-0')}>{icon}</span>}
            <div className="relative grid size-6 place-items-center">
              {canClose && <Hint label={`Remove case ${i + 1}`}>
                <Button variant="ghost" size="icon-xs" aria-label={`Remove case ${i + 1}`}
                  className={cn('text-muted-foreground transition-none hover:bg-foreground/10 hover:text-foreground focus-visible:ring-inset motion-safe:transition-[color,background-color,opacity] motion-safe:duration-150 dark:hover:bg-foreground/10',
                    !showClose && 'pointer-events-none opacity-0 group-hover/case:pointer-events-auto group-hover/case:opacity-100 group-focus-within/case:pointer-events-auto group-focus-within/case:opacity-100',
                    selected && 'pointer-coarse:pointer-events-auto pointer-coarse:opacity-100')}
                  onClick={() => remove(i)}><X /></Button>
              </Hint>}
            </div>
          </div>;
        })}
      </div>
      {overflow && <>
        <Button variant="ghost" size="icon-xs" className="size-7" aria-label="Next case"
          disabled={active === cases.length - 1} onClick={() => samples.select(active + 1)}><ChevronRight /></Button>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="ghost" size="icon-xs" className="size-7" aria-label="All cases"><ChevronDown /></Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-44">
            <DropdownMenuRadioGroup value={String(active)} onValueChange={v => { samples.select(Number(v)); reveal(Number(v)); }}>
              {results.map((_, i) => <DropdownMenuRadioItem key={i} value={String(i)}>{label(i)}</DropdownMenuRadioItem>)}
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </>}
      <Hint label={full ? 'Case limit reached' : 'Add case'}>
        <Button variant="ghost" size="icon-sm" className="size-7 text-muted-foreground" aria-label="Add case" disabled={running !== null || full}
          onClick={() => { samples.add(); focusInput(); }}><Plus /></Button>
      </Hint>
    </div>
    {multiple && !hasBrute && <Hint label={`Run case ${active + 1}`} shortcut="Mod+Shift+Enter">
      <Button size="xs" variant="outline" aria-label={`Run case ${active + 1}`} className="h-7 tabular-nums @min-[320px]:w-26" disabled={running !== null || building}
        onClick={() => samples.execute(active)}><Play /><span className="@max-[320px]:sr-only">Run case {active + 1}</span></Button>
    </Hint>}
    <Dialog.Root open={confirm !== undefined} onOpenChange={open => { if (!open) setConfirm(undefined); }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
        <Dialog.Content onCloseAutoFocus={event => {
          event.preventDefault();
          strip.current?.querySelector<HTMLButtonElement>('[aria-pressed=true]')?.focus({ preventScroll: true });
        }} className="fixed left-1/2 top-1/2 z-50 grid w-[min(24rem,92vw)] -translate-x-1/2 -translate-y-1/2 gap-3 rounded-xl border bg-popover p-4 text-popover-foreground shadow-lg">
          <Dialog.Title className="font-semibold">Remove case {(confirm ?? active) + 1}?</Dialog.Title>
          <Dialog.Description className="text-sm text-muted-foreground">This deletes its input, expected output and run result.</Dialog.Description>
          <div className="flex justify-end gap-2">
            <Dialog.Close asChild><Button variant="outline">Cancel</Button></Dialog.Close>
            <Button variant="destructive" aria-label="Confirm removal" onClick={() => { if (confirm !== undefined) samples.remove(confirm); setConfirm(undefined); }}>Remove case</Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  </div>;
}

type Props = { samples: Samples; children: ReactNode; building: boolean; source: string; tools: PlayTools };

export function SamplePanel({ samples, children, building, source, tools }: Props) {
  const { active, cases, running, current } = samples;
  const sample = cases[active];
  const diff = current.diff;
  const input = useRef<HTMLTextAreaElement>(null);
  const output = useRef<HTMLDivElement>(null);
  const [answer, setAnswer] = useState<{ source: string; index: number; draw: Draw }>();
  const [replace, setReplace] = useState(false);
  const [error, setError] = useState('');
  const [action, setAction] = useState<'brute' | 'compare'>();
  const visible = tools.panel === 'Tests';
  const busy = visible && tools.busy;
  const pending = visible && tools.pending;
  const showRun = samples.busy;

  const { choices, alt } = tools;
  const target = alt?.name ?? '';
  const picker = <TargetPicker choices={choices} value={target} disabled={tools.pending || tools.inspecting}
    onChange={name => { if (busy) tools.stop(); tools.setTarget(name); }} />;
  const draw = answer?.index === active && answer.source === source && answer.draw.input === sample.input
    ? answer.draw : undefined;
  const canCompare = !building && running === null && !tools.inspecting;
  const { multi, test, selectTest } = samples;
  const panel = useTestHover(multi);
  useEffect(() => {
    const pane = output.current?.querySelector('pre');
    if (multi && pane) revealTest(pane, test);
  }, [multi, test]);
  useEffect(() => {
    if (busy) tools.stop();
    setReplace(false);
    setAnswer(undefined);
    setError('');
  }, [active, sample.input, source, running, target]);
  useEffect(() => { setReplace(false); }, [sample.expected, visible]);
  function compare(action: 'brute' | 'compare') {
    if (building || running !== null || tools.busy) return;
    setAction(action);
    setError('');
    setReplace(false);
    void tools.start(async signal => {
      const execute = action === 'brute' ? runBrute : compareInput;
      const draw = await execute({ source, target }, sample.input, signal);
      setAnswer({ source, index: active, draw });
    }, message => { setAnswer(undefined); setError(message); });
  }
  const previous = useRef(current);
  useEffect(() => {
    if (running !== null) return;
    const last = previous.current;
    previous.current = current;
    if (visible && !draw && last.result !== current.result && last.status !== current.status && current.result && current.status !== 'Stale') {
      const target = output.current;
      (target?.querySelector('mark') ?? target)?.scrollIntoView({ block: 'nearest' });
    }
  }, [running, current]);
  return (
    <section ref={panel} aria-label="Tests" className="flex h-full flex-col text-xs">
      <CaseStrip hasBrute={!!alt} samples={samples} building={building} focusInput={() => input.current?.focus()} />
      <div tabIndex={0} className="@container flex min-h-0 flex-1 flex-col gap-3 overflow-auto [scrollbar-gutter:stable] [overflow-anchor:none] p-3 [&>*]:shrink-0">
        <div className="flex items-center gap-1">
          <label htmlFor="sample-input" className="mr-auto shrink-0 font-medium">Input{alt && ` · Case ${active + 1}`}</label>
          {picker}
          {multi && <HoverNumber />}
        </div>
        <div className="relative -mt-1">
          <Textarea ref={input} id="sample-input" aria-label="Input" className={cn(inputStyle, 'relative z-1 mt-0')} placeholder="Standard input"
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
          {multi && <InputBands field={input} batch={multi} test={test} value={sample.input} />}
        </div>
        {alt && <div role="group" aria-label={'Run case ' + (active + 1)}
          className="flex flex-wrap items-center gap-1.5">
            <Button size="sm" className="min-w-[4.25rem] @[20rem]:min-w-[7rem]"
              disabled={building || pending} aria-label={showRun ? 'Stop case' : 'Run case ' + (active + 1)} title="Ctrl+Shift+Enter"
              onClick={() => {
                if (showRun) samples.stop();
                else if (!busy && !building) void samples.execute(active);
              }}>
              {showRun ? 'Stop' : <><Play /><span>Run<span className="hidden @[20rem]:inline"> Case {active + 1}</span></span></>}
            </Button>
            {(['brute', 'compare'] as const).map(kind => {
              const stopping = pending && action === kind;
              return <Button key={kind} size="sm" className="w-[5.5rem] px-2" variant="outline"
                disabled={!stopping && (!canCompare || pending)}
                onClick={() => stopping ? tools.stop() : compare(kind)}>
                {stopping ? 'Stop' : kind === 'brute' ? 'Run brute' : 'Compare'}
              </Button>;
            })}
        </div>}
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
        {(draw || error) && <div className="space-y-2">
          {error && <pre role="alert" className="whitespace-pre-wrap text-destructive"><DiagnosticText text={error} /></pre>}
          {draw && <Answers draw={draw} saved={sample.expected} />}
          {draw?.expected !== undefined && draw.expected !== sample.expected && !replace && !pending && (
            <Button size="xs" variant="outline" onClick={() => {
              if (busy) return;
              if (sample.expected !== undefined) setReplace(true);
              else samples.edit({ ...sample, expected: draw.expected });
            }}>Use brute output</Button>
          )}
          {replace && draw?.expected !== undefined && <div className="flex flex-wrap items-center gap-2 rounded-md bg-muted p-2">
            <span>Replace the saved answer for Case {active + 1}?</span>
            <Button size="xs" variant="outline" onClick={() => setReplace(false)}>Cancel</Button>
            <Button size="xs" onClick={() => samples.edit({ ...sample, expected: draw.expected })}>Replace</Button>
          </div>}
        </div>}
        <div hidden={!!draw || !!error || pending} ref={output} className="space-y-1">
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
