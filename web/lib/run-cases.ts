import type { CaseResult, CaseRun, Sample } from './cases';
import { ran, run, type JobProgress } from './cpl';
import { matchCases } from './multitest';

export type CaseEvents = {
  only?: number;
  progress?: JobProgress;
  started: (index: number) => void;
  finished: (index: number, record: CaseRun) => void;
};

/** Each input gets a fresh run. Only worker and build failures invalidate the rest. */
export async function runCases(source: string, cases: readonly Sample[], signal: AbortSignal, events: CaseEvents) {
  for (const [i, { input }] of cases.entries()) {
    if (signal.aborted) return;
    if (events.only !== undefined && events.only !== i) continue;
    events.started(i);
    const start = performance.now();
    let result: CaseResult;
    let built = false;
    try {
      const raw = await run(source, input, undefined, signal, 'samples', events.progress);
      built = raw.kind === 'ran';
      const batch = raw.kind === 'ran' ? matchCases(input, raw.stdout, raw.caseSpans, raw.countedCases) : undefined;
      result = { kind: 'output', ...ran(raw), batch };
    } catch (error) {
      result = { kind: 'error', message: error instanceof Error ? error.message : 'Could not run tests. Try again.' };
    }
    if (signal.aborted) return;
    events.finished(i, { source, input, ms: performance.now() - start, result });
    if (result.kind === 'error') return 'worker-error';
    if (!built) return 'diagnostics';
  }
  return 'complete';
}
