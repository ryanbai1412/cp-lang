'use client';

import type { JobPhase, Ran } from '@/lib/cpl';
import { formatDiagnostics } from '@/lib/cpl';
import type { CaseResult, Difference } from '@/lib/cases';
import { outputBands, wholeLines } from '@/lib/multitest';
import { cn } from '@/lib/utils';
import { Shortcut } from '@/components/ui/shortcut';
import { CompilerPhase } from './compiler-status';
import { DiagnosticText } from './diagnostic-text';
import { sampleText } from './sample-panel';
import { bandStyle } from './test-bands';
import type { Samples } from './use-samples';

type Result = { kind: 'idle' } | { kind: 'running'; phase?: JobPhase } | CaseResult;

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
