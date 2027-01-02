'use client';

import { useRef, useState } from 'react';
import { Play, Square } from 'lucide-react';
import { CodeEditor } from './editor/code-editor';
import { Button } from './ui/button';
import { DiagnosticLink, DiagnosticText } from './diagnostic-text';
import type { PlayTools } from './use-play-tools';
import { useDraft } from '@/lib/draft';
import { compare, generate, shrink, type Comparison, type Generator, type Programs } from '@/lib/stress';
import type { Sample } from '@/lib/cases';

type Props = {
  starter: Generator;
  solution: string;
  scope: string;
  selection: () => string;
  tools: PlayTools;
  debug: (input: string) => void;
  add?: (sample: Sample) => void;
};

type Report = {
  programs: Programs;
  seed: number;
  input?: string;
  original?: Comparison & { programs: Programs };
  smaller?: Comparison & { programs: Programs };
  passed?: number;
};

const block = 'max-h-32 overflow-auto rounded-md bg-muted p-2 font-mono text-xs';
const numeric = 'h-8 w-20 rounded-md border bg-background px-2 font-mono text-sm';

function Result({ result }: { result: Comparison }) {
  const { difference: diff, trap } = result;
  const singleToken = diff && result.actual.trim() === diff.actual && result.expected.trim() === diff.expected;
  return <>
    <strong className="block break-words" role="status">
      {trap ? <>
        <DiagnosticLink code={trap.code} />{trap.line && ` at line ${trap.line}`} · {trap.message}
      </> : diff ? `Token ${diff.number} differs` : 'Outputs match'}
    </strong>
    {diff && !singleToken && <p className="break-all font-mono">Expected {diff.expected ?? 'end of output'}, got {diff.actual ?? 'end of output'}</p>}
    <div className="grid grid-cols-2 gap-2">
      <div className="min-w-0">Solution<pre tabIndex={0} className={block}>{result.actual || 'Empty'}</pre></div>
      <div className="min-w-0">Brute<pre tabIndex={0} className={block}>{result.expected || 'Empty'}</pre></div>
    </div>
  </>;
}

export default function StressPanel({ starter, solution, scope, selection, tools, debug, add }: Props) {
  const [brute, setBrute] = useDraft('', 'brute:' + scope, undefined, 'brute');
  const [generator, setGenerator] = useDraft(starter.body, 'generator:' + scope, undefined, 'generator');
  const [seedText, setSeed] = useState('1412');
  const [countText, setCount] = useState('100');
  const [report, setReport] = useState<Report>();
  const [showOriginal, setOriginal] = useState(false);
  const [progress, setProgress] = useState('');
  const [error, setError] = useState('');
  const programs = { solution, generator: { helper: starter.helper, body: generator }, brute };
  const results = useRef<HTMLDivElement>(null);
  const seed = Number(seedText);
  const count = Number(countText);
  const validSeed = /^\d+$/.test(seedText) && Number.isSafeInteger(seed + 10000);
  const validCount = /^\d+$/.test(countText) && Number.isInteger(count) && count >= 1 && count <= 10000;
  const same = brute.trim() === solution.trim();
  const ready = !!brute.trim() && !same;
  const current = showOriginal ? report?.original : report?.smaller ?? report?.original;
  const input = current?.input ?? report?.input;
  const snapshot = current?.programs ?? (report?.passed ? report.programs : undefined);
  const changedBrute = !!snapshot && snapshot.brute !== brute;
  const changedSolution = !!snapshot && snapshot.solution !== solution;
  const changedGenerator = report && report.programs.generator.body !== generator;

  // Keep the last replayable case until its replacement is ready. A stopped
  // run or a broken edit in any of the three editors can leave us here.
  function publish(next: Report) {
    setOriginal(false);
    setReport(next);
  }

  function start(action: 'preview' | 'stress' | 'replay') {
    results.current?.scrollTo(0, 0);
    setError('');
    void tools.start(async signal => {
      if (action === 'replay' && input !== undefined && report) {
        setProgress('Checking input…');
        const checked = await compare(programs, input, signal);
        const key = showOriginal || !report.smaller ? 'original' : 'smaller';
        setReport({ ...report, [key]: { ...checked, programs } });
        return;
      }
      const total = action === 'preview' ? 1 : count;
      for (let i = 0; i < total; i++) {
        const next = seed + i;
        setProgress(action === 'preview' ? 'Generating…' : `Case ${i + 1} of ${count} · seed ${next}`);
        const text = await generate(programs.generator, next, signal);
        if (action === 'preview') {
          publish({ programs, seed: next, input: text });
          return;
        }
        const original = await compare(programs, text, signal);
        if (!original.difference && !original.trap) continue;
        const failure = { programs, seed: next, original: { ...original, programs } };
        publish(failure);
        setProgress('Shrinking…');
        await shrink(programs, next, original, signal, smaller => setReport({ ...failure, smaller: { ...smaller, programs } }));
        return;
      }
      publish({ programs, seed, passed: count });
    }, setError);
  }

  const canStart = ready && validSeed && validCount && !!generator.trim();
  return (
    <section aria-label="Stress" onKeyDownCapture={e => {
      // CodeMirror consumes Mod-Enter, including in editors without a Run action.
      if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
        e.preventDefault();
        e.stopPropagation();
        if (!tools.busy && canStart) start('stress');
      }
    }} className="flex h-full flex-col text-xs">
      <div className="flex flex-wrap items-center gap-2 border-b p-3">
        <label className="grid gap-1">Seed<input className={numeric} inputMode="numeric" value={seedText}
          onChange={e => setSeed(e.target.value)} /></label>
        <label className="grid gap-1">Cases<input className={numeric} inputMode="numeric" value={countText}
          onChange={e => setCount(e.target.value)} /></label>
        {tools.busy
          ? <Button size="sm" variant="outline" className="mt-5" onClick={tools.stop}><Square />Stop</Button>
          : <Button size="sm" className="mt-5" disabled={!canStart}
              onClick={() => start('stress')}><Play />Start stress</Button>}
        {!validSeed && <p>Enter a nonnegative integer seed.</p>}
        {!validCount && <p>Choose 1–10,000 cases.</p>}
        {tools.busy && <span role="status" className="w-full tabular-nums">{progress}</span>}
      </div>
      <div tabIndex={0} ref={results} className="min-h-0 flex-1 space-y-4 overflow-auto p-3">
        {error && <pre role="alert" className="whitespace-pre-wrap break-words text-destructive"><DiagnosticText text={error} /></pre>}
        {report && <div className="space-y-2 border-b pb-3">
          {changedGenerator && <p className="text-muted-foreground">Input from an earlier generator</p>}
          {changedBrute && current
            ? <p className="text-muted-foreground">Brute changed. Replay to update the expected output.</p>
            : (changedSolution || changedBrute) && <p className="text-muted-foreground">Earlier solution or brute</p>}
          {report.passed && <p role="status">{report.passed} passed · seeds {report.seed}–{report.seed + report.passed - 1}</p>}
          {input !== undefined && <>
            <div className="flex flex-wrap items-center gap-2">
              <span className="mr-auto font-medium">Input · seed {report.seed}</span>
              {report.smaller && ['Smaller', 'Original'].map(label =>
                <Button key={label} size="xs" variant="ghost" aria-pressed={showOriginal === (label === 'Original')}
                  className="aria-pressed:bg-muted" onClick={() => setOriginal(label === 'Original')}>{label}</Button>)}
            </div>
            <pre className={block} tabIndex={0} aria-label="Generated input">{input || 'Empty'}</pre>
            {current && <Result result={current} />}
            <div className="flex flex-wrap gap-2">
              <Button size="sm" variant="outline" disabled={tools.busy || !ready} onClick={() => start('replay')}>
                {current ? 'Replay' : 'Compare input'}
              </Button>
              <Button size="sm" variant="outline" disabled={tools.busy} onClick={() => debug(input)}>Debug input</Button>
              {current && <Button size="sm" variant="secondary" disabled={!add || tools.busy || changedBrute}
                onClick={() => add?.({ input, expected: current.expected })}>{add ? 'Add as test' : 'Case limit reached'}</Button>}
            </div>
          </>}
        </div>}
        <div className="space-y-2">
          <h3 className="text-sm font-semibold">Brute</h3>
          {!brute && <>
            <p>Write a simple solution that reads the same input. Select the input lines in your submission to reuse them here.</p>
            <Button size="xs" variant="outline" onClick={() => {
              const text = selection();
              setError(text ? '' : 'Select the lines to copy in your solution first.');
              if (text) setBrute(text.trimEnd() + '\n');
            }}>Copy selection</Button>
          </>}
          {same && <p>Both programs are identical. Change the brute before comparing.</p>}
          <CodeEditor label="Brute source" value={brute} onChange={setBrute} className="max-h-72 min-h-28 rounded-md border" />
        </div>
        <div className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-sm font-semibold">Generator</h3>
            <Button size="xs" variant="outline" disabled={tools.busy || !validSeed || !generator.trim()}
              onClick={() => start('preview')}>Preview input</Button>
          </div>
          <p>Print one input. <code>draw(lo, hi)</code> includes both ends. Stress tries smaller draws after a failure.</p>
          <CodeEditor label="Generator source" value={generator} prefix={starter.helper} onChange={setGenerator}
            className="max-h-72 min-h-24 rounded-md border" />
          <details><summary className="cursor-pointer text-muted-foreground">View draw helper</summary>
            <pre tabIndex={0} className={block}>{starter.helper}</pre></details>
        </div>
        <p className="text-muted-foreground">Brute and generator drafts sync with your workspace when signed in. Share links include only the solution and tests.</p>
      </div>
    </section>
  );
}
