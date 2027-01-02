'use client';

import { EditorInput } from '@/components/ui/editor-input';
import { useContext, useEffect, useRef, useState } from 'react';
import { ChevronDown, Play, Plus, Square } from 'lucide-react';
import type { PlayTools } from './use-play-tools';
import { Button } from './ui/button';
import { TargetPicker, Answers, block } from './stress-session';
import { compare, preview as generatePreview, search as searchInputs, type Draw, type Stats } from '@/lib/stress';
import { DiagnosticText } from './diagnostic-text';
import { DraftContext } from '@/lib/draft';
import type { Sample } from '@/lib/cases';

type Props = {
  solution: string;
  navigate: (pos: number, insert?: string) => void;
  tools: PlayTools;
  debug: (input: string) => void;
  add: (sample: Sample) => void;
  full: boolean;
  existing: (input: string) => number;
};
type Search = { source: string; stats: Stats; count: number; seconds: number };
type Preview = { source: string; seed: string; draw: Draw; number: number };
type Replay = { source: string; draw: Draw };

// Each worker update describes the previous 150 ms. Stay behind the
// confirmed totals and snap to the last sample on stop or failure.
function useCounters(stats: Stats, live: boolean) {
  const shown = useRef(stats);
  const [frame, setFrame] = useState(stats);
  const animate = live && !stats.failures.length && stats.status === 'running'
    && typeof window.requestAnimationFrame === 'function'
    && !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  useEffect(() => {
    const from = shown.current;
    if (!animate || from.checked >= stats.checked) {
      shown.current = stats;
      setFrame(stats);
      return;
    }
    const start = performance.now();
    let id: number;
    function step(now: number) {
      const fraction = Math.max(0, Math.min(1, (now - start) / 150));
      const interpolate = (key: 'checked' | 'distinct' | 'elapsed') =>
        Math.floor(from[key] + (stats[key] - from[key]) * fraction);
      shown.current = { ...stats, checked: interpolate('checked'), distinct: interpolate('distinct'), elapsed: interpolate('elapsed') };
      setFrame(shown.current);
      if (fraction < 1) id = requestAnimationFrame(step);
    }
    id = requestAnimationFrame(step);
    return () => cancelAnimationFrame(id);
  }, [animate, stats]);
  return animate && frame.checked <= stats.checked ? frame : stats;
}

function Progress({ search, live }: { search: Search; live: boolean }) {
  const { stats, count, seconds } = search;
  const { checked, distinct, elapsed } = useCounters(stats, live);
  const { failures, status, capped } = stats;
  const duration = elapsed / 1000;
  const portion = Math.min(1, Math.max(count ? checked / count : 0, seconds ? duration / seconds : 0));
  const searching = live && status === 'running';
  const phase = searching ? (failures.length ? 'Finding more failures…' : 'Searching…')
    : status === 'running' ? 'Stopped' : failures.length ? 'Search finished'
    : status === 'time' ? 'Time limit reached' : 'Case limit reached';
  const values = [
    [checked.toLocaleString(), 'checked'],
    [distinct.toLocaleString() + (capped ? '+' : ''), 'distinct'],
    [Math.round(stats.checked * 1000 / Math.max(stats.elapsed, 1)).toLocaleString(), 'cases/s'],
    [searching ? duration.toFixed(1) + ' s' : duration < 1 ? Math.round(elapsed) + ' ms' : duration.toFixed(1) + ' s', 'elapsed'],
  ];
  return <div className="space-y-2">
    <div role="status" className="flex items-center gap-2 text-sm font-medium">
      {searching && <span className="size-2 rounded-full bg-emerald-500 motion-safe:animate-pulse" />}
      {phase}
      {stats.rechecked && <span className="text-xs text-muted-foreground">Rechecked input agrees</span>}
    </div>
    {(count > 0 || seconds > 0) && <div role="progressbar" aria-label="Search budget used"
      aria-valuenow={Math.round(portion * 100)} className="h-1.5 overflow-hidden rounded-full bg-muted">
      <div className="h-full bg-primary motion-safe:transition-[width]" style={{ width: portion * 100 + '%' }} />
    </div>}
    <dl className="grid grid-cols-[repeat(auto-fit,minmax(5rem,1fr))] gap-2 tabular-nums">
      {values.map(([value, label]) => <div key={label} className="flex flex-col-reverse">
        <dt className="text-xs text-muted-foreground">{label}</dt>
        <dd className="font-medium break-all">{value}</dd>
      </div>)}
    </dl>
  </div>;
}

function bounded(value: string, min: number) {
  return value.trim() !== '' && Number.isSafeInteger(+value) && +value >= min;
}

export default function StressPanel({ solution, navigate, tools, debug, add, existing, full }: Props) {
  const saved = useContext(DraftContext)?.file;
  const [seed, setSeed] = useState('1412');
  const [count, setCount] = useState('');
  const [seconds, setSeconds] = useState('');
  const [advanced, setAdvanced] = useState(false);
  const [search, setSearch] = useState<Search>();
  const [preview, setPreview] = useState<Preview>();
  const [replay, setReplay] = useState<Replay>();
  const [index, setIndex] = useState(0);
  const [original, setOriginal] = useState(false);
  const [error, setError] = useState('');
  const [activity, setActivity] = useState('');
  const runningSource = useRef<string | null>(null);
  const { choices, alt, plan, inspecting, planError } = tools;
  const target = alt?.name ?? '';
  const picker = <TargetPicker choices={choices} value={target} disabled={tools.pending || inspecting}
    onChange={name => { tools.stop(); tools.setTarget(name); }} />;
  const gen = plan?.generators[0];
  const ranges = plan?.ranges ?? [];
  const inferred = ranges.length > 0;
  const multipleGenerators = (plan?.generators.length ?? 0) > 1;
  const canGenerate = !multipleGenerators && (!!gen || inferred);
  const ready = !!alt && !inspecting && !planError;
  const validSeed = bounded(seed, 0);
  const validLimits = (!count || bounded(count, 1)) && (!seconds || bounded(seconds, 1));
  const visible = tools.panel === 'Stress';
  const busy = visible && tools.busy;
  const waiting = visible && tools.pending;

  // A half-typed edit can temporarily remove the selected alternative.
  // Keep the last counterexample until a different target is chosen.
  const previousTarget = useRef(target);
  useEffect(() => {
    if (!target || previousTarget.current === target) return;
    previousTarget.current = target;
    setSearch(undefined);
    setReplay(undefined);
    setPreview(undefined);
    setError('');
    setIndex(0);
    setOriginal(false);
  }, [target]);

  const failures = search?.stats.failures ?? [];
  const failure = failures[index];
  const selected = original && failure?.original ? failure.original : failure;
  const currentPreview = preview && preview.source === solution && preview.seed === seed;
  const freshReplay = replay && replay.draw.input === selected?.input && replay.source === solution;
  const draw = preview?.draw ?? (freshReplay ? replay.draw : selected);
  const previous = preview ? preview.source !== solution : search && search.source !== solution;
  const stale = previous && (!!preview || !freshReplay);
  const checkFix = !preview && !!selected && previous;
  const canStart = ready && canGenerate && validSeed && validLimits;
  const duplicate = draw ? existing(draw.input) : -1;

  useEffect(() => {
    if (runningSource.current !== null && runningSource.current !== solution && visible) tools.stop();
    setError('');
  }, [solution, visible]);

  function sourceButton(label: string, position: number | null) {
    if (position === null || inspecting) return <code>{label}</code>;
    const line = solution.slice(0, position).split('\n').length;
    const title = 'Go to ' + label + ' on line ' + line;
    return <button type="button" title={title} aria-label={title} onClick={() => navigate(position)}
      className="inline-flex max-w-full flex-wrap items-baseline gap-1.5 rounded px-1 -mx-1 font-mono hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring">
      <span className="break-all">{label}</span><span className="text-xs text-muted-foreground">L{line}</span>
    </button>;
  }

  function choose(i: number, useOriginal = false) {
    setIndex(i);
    setOriginal(useOriginal);
    setReplay(undefined);
    setError('');
  }

  function run(action: 'start' | 'continue' | 'preview' | 'compare') {
    if (tools.busy) return;
    const input = action === 'compare' || action === 'continue' ? draw?.input : undefined;
    if ((action === 'compare' || action === 'continue') && input === undefined) return;
    const cursor = action === 'preview' && currentPreview ? preview.draw.cursor : undefined;
    setError('');
    setActivity({ preview: 'Generating input…', compare: 'Comparing…', continue: 'Checking fix…', start: 'Preparing search…' }[action]);
    void tools.start(async signal => {
      runningSource.current = solution;
      const job = { source: solution, target };
      try {
        if (action === 'preview') {
          const next = await generatePreview(solution, +seed, cursor ?? 0, signal);
          setPreview({ source: solution, seed, draw: next, number: next.cursor });
          return;
        }
        if (action === 'compare' && input !== undefined) {
          const result = await compare(job, input, signal);
          if (preview) {
            const cursor = currentPreview ? preview.draw.cursor : undefined;
            setPreview({ ...preview, source: solution, draw: { ...result, cursor } });
          } else {
            setReplay({ source: solution, draw: result });
          }
          return;
        }
        let first = true;
        const limits = { count: +count, seconds: +seconds };
        await searchInputs({ ...job, ...limits, seed: +seed, ranges, replay: input }, signal, stats => {
          if (first) {
            first = false;
            setActivity('');
            choose(0);
            setPreview(undefined);
          }
          setSearch({ source: solution, stats, ...limits });
        });
      } finally {
        runningSource.current = null;
      }
    }, setError);
  }

  function addGenerator() {
    const body = inferred ? ranges.map(r => 'print(gen(' + r.lo + '..=' + r.hi + '))').join('\n    ') : 'todo';
    navigate(solution.length, '\n@gen fn input():\n    ' + body + '\n');
  }

  const solutionLink = alt && alt.of !== 'program' ? sourceButton(alt.of, alt.solution) : <code>program</code>;
  const bruteLink = alt && sourceButton(alt.name, alt.offset);
  const startWidth = checkFix ? "w-[12rem]" : "w-[7.75rem]";

  return <section tabIndex={0} aria-label="Stress" onKeyDown={event => {
    if ((event.ctrlKey || event.metaKey) && event.key === 'Enter' && canStart) {
      event.preventDefault();
      run(checkFix ? 'continue' : 'start');
    }
  }} className="flex h-full flex-col gap-4 overflow-auto [scrollbar-gutter:stable] [overflow-anchor:none] p-4 text-sm [&>*]:shrink-0">
    {(saved?.brute || saved?.generator) && <details className="text-xs">
      <summary className="cursor-pointer">Previous Stress drafts</summary>
      <p className="my-2">Copy these drafts into the editor under <code>@alt(program)</code> and <code>@gen</code>. Replace <code>draw(lo, hi)</code> with <code>gen(lo..=hi)</code>.</p>
      {saved.brute && <><h3>Brute</h3><pre tabIndex={0} className={block}>{saved.brute}</pre></>}
      {saved.generator && <><h3>Generator</h3><pre tabIndex={0} className={block}>{saved.generator}</pre></>}
    </details>}
    {!plan && !planError && <p role="status">Checking inputs and targets…</p>}
    {planError && <p role="alert">{planError}</p>}
    {plan && <div className="space-y-4">
      {picker}
      <div className="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-5 gap-y-2">
        {choices.length > 1 ? <>
          <span className="text-muted-foreground">Solution</span>
          <div>{solutionLink}</div>
          <span className="text-muted-foreground">Brute</span>
          <div>{bruteLink}</div>
        </> : <>
          <span className="text-muted-foreground">Compare</span>
          {alt ? <div className="flex flex-wrap items-baseline gap-2">
            {solutionLink}
            <span className="text-muted-foreground">vs</span>
            {bruteLink}
        </div> : <Button size="sm" disabled={inspecting} className="justify-self-start" onClick={() => navigate(solution.length,
          '\n@alt(program)\nfn brute():\n    todo\n')}><Plus />Add brute</Button>}
        </>}
        <span className="text-muted-foreground">Inputs</span>
        {gen ? <div>{sourceButton(gen.name + '()', gen.offset)}</div> :
          inferred ? <div>{ranges.map(r => r.lo + '…' + r.hi).join(', ')}</div> :
          <Button className="justify-self-start" variant="outline" size="sm" disabled={inspecting} onClick={addGenerator}><Plus />Add generator</Button>}
      </div>
      {multipleGenerators && <p role="alert">Keep one @gen for all targets, or compare a known input in Tests.</p>}
      {!multipleGenerators && !canGenerate && <p>Use a generator for these reads, or compare a known input in Tests.</p>}

    </div>}
    {canGenerate && <div className="flex flex-wrap items-center gap-2">
      {waiting ? <Button className={startWidth} size="sm" variant="outline" onClick={tools.stop}><Square />Stop</Button> :
        alt && <Button className={startWidth} size="sm" disabled={!canStart} onClick={() => run(checkFix ? 'continue' : 'start')}>
          <Play />{checkFix ? 'Check fix & continue' : 'Start stress'}
        </Button>}
      <Button size="sm" className="w-[7.25rem]" variant="outline" disabled={waiting || !validSeed || inspecting}
        onClick={() => run('preview')}>
        {!preview ? 'Preview input' : currentPreview && preview.draw.cursor ? 'Next input' : 'New preview'}
      </Button>
      <Button className="ml-auto text-muted-foreground" variant="ghost" size="sm" aria-expanded={advanced}
        onClick={() => setAdvanced(!advanced)}>Advanced<ChevronDown className={advanced ? 'rotate-180' : ''} /></Button>
    </div>}
    {!canGenerate && waiting && <Button size="sm" variant="outline" onClick={tools.stop}><Square />Stop</Button>}
    {advanced && canGenerate && <div className="space-y-2">
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,6.75rem),1fr))] gap-2">
        {([[seed, setSeed, 'Seed', 0], [count, setCount, 'Max cases', 1], [seconds, setSeconds, 'Seconds', 1]] as const).map(([value, change, name, min]) =>
          <label key={name} className="grid min-w-0 gap-1 text-xs text-muted-foreground">{name}
            <EditorInput type="number" min={min} max={Number.MAX_SAFE_INTEGER} required={min === 0} disabled={waiting}
              placeholder={min ? 'Unlimited' : undefined} className="h-8 w-full min-w-0 rounded-md border bg-background px-2 text-sm text-foreground invalid:border-destructive"
              value={value} onChange={e => { if (busy) tools.stop(); change(e.target.value); if (!min) setPreview(undefined); }} />
          </label>)}
      </div>
      {!gen && <Button size="xs" variant="outline" disabled={waiting || inspecting} onClick={addGenerator}><Plus />Add generator</Button>}
    </div>}
    {(!validLimits || !validSeed) && <p role="alert">Use a nonnegative whole seed and positive whole limits, or clear limits in Advanced.</p>}
    {waiting && activity && <span role="status" className="sr-only">{activity}</span>}
    {error && <pre role="alert" className="whitespace-pre-wrap break-all text-xs text-destructive"><DiagnosticText text={error} /></pre>}
    {(search || preview) && <div className="space-y-3 border-t pt-3">
      {previous && <p className="text-xs text-muted-foreground">{preview ? 'Preview from previous code' : 'Search from previous code'}</p>}
      {!preview && search && <Progress search={search} live={busy && !activity} />}
      {preview && <div className="flex items-center justify-between gap-2">
        <strong className="font-medium">Preview {preview.number}</strong>
        <Button size="xs" variant="ghost" onClick={() => {
          if (busy) tools.stop();
          setPreview(undefined);
          setError('');
        }}>{search ? 'Back to results' : 'Close preview'}</Button>
      </div>}
      {!preview && failure && <div role="group" aria-label="Failing inputs" className="flex flex-wrap items-center gap-1">
        <span className="mr-1 text-xs text-muted-foreground">{failures.length === 1 ? 'Failing input' : 'Failing inputs'}</span>
        {failures.length > 1 && failures.map((item, i) => <Button key={i} size="xs" variant={i === index ? 'secondary' : 'ghost'}
          aria-pressed={i === index} aria-label={'Failing input ' + (i + 1)} title={item.input.slice(0, 120)}
          disabled={waiting && !!activity} onClick={() => choose(i)}>{i + 1}</Button>)}
        {failure.original && <Button className="ml-auto" size="xs" variant="outline" disabled={waiting}
          onClick={() => choose(index, !original)}>{original ? 'Show smaller' : 'Show original'}</Button>}
      </div>}
      {draw && <>
        <pre tabIndex={0} aria-label="Generated input" className={block + (preview ? " h-24" : "")}>{draw.input || 'Empty input'}</pre>
        {!preview && freshReplay && <p className="text-xs text-muted-foreground">Replay on current code</p>}
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant="outline" className="min-w-[8rem]" disabled={!ready || waiting} onClick={() => run('compare')}>
            {draw.expected !== undefined ? 'Replay' : 'Compare input'}
          </Button>
          <Button size="sm" variant="outline" disabled={waiting} onClick={() => debug(draw.input)}>Debug input</Button>
          <Button size="sm" variant="outline" disabled={(full && duplicate < 0) || waiting || !!stale}
            onClick={() => add({ input: draw.input, expected: draw.expected })}>
            {duplicate >= 0 ? 'Open Case ' + (duplicate + 1) : full ? 'Case limit reached' : 'Add as test'}
          </Button>
        </div>
        <Answers draw={draw} />
      </>}
    </div>}
  </section>;
}
