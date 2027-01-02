'use client';

import { useContext, useMemo, useState } from 'react';
import { MAX_CASES, parseCases, verdict, type CaseRun, type Sample } from '@/lib/cases';
import { useEditorSettings } from '@/lib/editor-settings';
import { DraftContext, useDraft } from '@/lib/draft';
import { useCaseRunner } from './use-case-runner';
import { useDelayedBusy } from './compiler-status';
import { toast } from 'sonner';
import type { Iteration } from '@/lib/multitest';

export type Samples = ReturnType<typeof useSamples>;

export function useSamples(source: string, starter: string, stdin: string, initial?: Sample[]) {
  const seed = initial ? JSON.stringify(initial) : stdin;
  const legacy = useMemo(() => initial && ({
    initial: initial[0].input, scope: `in:${starter}`, convert: (input: string) => JSON.stringify([{ input }]),
  }), [initial, starter]);
  const [draft, save] = useDraft(seed, `${initial ? 'cases' : 'in'}:${starter}`, legacy, 'cases');
  const cases = useMemo(() => {
    if (!initial) return [{ input: draft }];
    try {
      return parseCases(JSON.parse(draft)) ?? initial;
    } catch {
      return initial;
    }
  }, [draft, initial]);
  const session = useContext(DraftContext)?.session;
  const [selected, setSelected] = useState(session?.selected ?? 0);
  const select = (index: number) => {
    if (session) session.selected = index;
    setSelected(index);
  };
  const [records, setRecords] = useState<(CaseRun | undefined)[]>([]);
  const { running, phase, stop, execute: batch } = useCaseRunner(source, cases);
  const busy = useDelayedBusy(running !== null);
  const active = Math.min(selected, cases.length - 1);
  const results = useMemo(() => cases.map((sample, i) => verdict('decimal-tokens', sample, source, records[i])), [cases, source, records]);
  const store = (next: Sample[]) => save(initial ? JSON.stringify(next) : next[0].input);
  const edit = (sample: Sample) => store(cases.map((c, i) => i === active ? sample : c));
  const add = (sample: Sample = { input: '' }) => {
    if (running !== null || cases.length >= MAX_CASES) return;
    store([...cases, sample]);
    select(cases.length);
  };
  const remove = (index: number) => {
    if (running !== null || cases.length < 2 || !cases[index]) return;
    store(cases.filter((_, i) => i !== index));
    setRecords((prev) => prev.filter((_, i) => i !== index));
    select(index < active ? active - 1 : Math.min(active, cases.length - 2));
  };
  const reset = () => {
    stop();
    save(seed);
    select(0);
    setRecords([]);
  };
  // The case in view stays in view: each case's button shows its verdict.
  const execute = (only?: number) =>
    batch({
      only,
      // Keep the last completed snapshot mounted while each replacement runs.
      begin: () => setRecords(prev => cases.map((_, i) => prev[i])),
      finished(i, record) {
        // Run all stops on a build error before reading any input. Show the
        // same diagnostic whichever case is selected.
        if (only === undefined && record.result.kind === 'output' && record.result.diagnostics.length) {
          setRecords(cases.map(({ input }) => ({ ...record, input })));
          return;
        }
        setRecords(prev => prev.map((v, index) => {
          if (index === i) return record;
          if (only === undefined && index > i && record.result.kind === 'error') return undefined;
          return v;
        }));
      },
    });
  const current = results[active];
  const result = current.result ?? (busy && running === active ? { kind: 'running', phase } as const : { kind: 'idle' } as const);
  const { values } = useEditorSettings();
  const multi = values.multitest && result.kind === 'output' && current.status !== 'Stale' &&
    result.batch && result.batch.iterations.length > 1 ? result.batch : undefined;
  const [picked, pick] = useState<{ sample: Sample; source: string; index: number; offset?: number }>();
  const offset = current.diff?.offset;
  const mismatch = !multi || offset === undefined ? -1 : multi.iterations.findIndex(
    item => item.outputStart <= offset && offset < item.outputStart + item.output.length,
  );
  const test = picked && picked.sample === cases[active] && picked.source === source && picked.offset === offset &&
    multi?.iterations[picked.index] ? picked.index : Math.max(0, mismatch);
  const selectTest = (index: number) => {
    if (multi?.iterations[index]) pick({ sample: cases[active], source, index, offset });
  };
  const extract = (iteration: Iteration) => {
    if (multi?.prefix === undefined || !iteration.complete || running !== null || cases.length >= MAX_CASES) return;
    const sample = { input: multi.prefix + iteration.input };
    void batch({
      only: cases.length,
      begin: () => add(sample),
      finished(i, record) {
        setRecords(prev => {
          const next = [...prev];
          next[i] = record;
          return next;
        });
        const out = record.result;
        if (out.kind !== 'output' || !out.ok || out.batch?.iterations.length !== 1 || !out.batch.iterations[0].complete)
          toast.warning('Could not verify the isolated test');
        else if (out.batch.iterations[0].output !== iteration.output)
          toast.warning('Output changed when run alone');
      },
    }, [...cases, sample]);
  };
  return { cases, results, current, result, active, select, edit, add, remove, execute, running, busy, phase, stop, reset, multi, test, mismatch, selectTest, extract };
}
