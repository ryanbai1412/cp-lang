'use client';

import { useEffect, useMemo, useRef, useState } from 'react';
import { firstDifference, MAX_CASES, parseCases, type Sample } from '@/lib/cases';
import { ran, run, type Ran } from '@/lib/cpl';
import { useDraft } from '@/lib/draft';

type RecordOfRun = {
  source: string;
  input: string;
  ms: number;
  result: ({ kind: 'output' } & Ran) | { kind: 'error'; message: string };
};

function verdict(sample: Sample, source: string, record?: RecordOfRun) {
  if (!record) return { status: 'Idle' } as const;
  const { result, ms } = record;
  if (record.source !== source || record.input !== sample.input) return { status: 'Stale', result, ms } as const;
  if (result.kind === 'error' || !result.ok) return { status: 'Error', result, ms } as const;
  if (sample.expected === undefined) return { status: 'Done', result, ms } as const;
  const diff = firstDifference(sample.expected, result.stdout);
  return { status: diff ? 'Fail' : 'Pass', result, ms, diff } as const;
}

export type Samples = ReturnType<typeof useSamples>;

export function useSamples(source: string, starter: string, stdin: string, initial?: Sample[]) {
  const seed = initial ? JSON.stringify(initial) : stdin;
  const legacy = useMemo(() => initial && ({
    initial: initial[0].input, scope: `in:${starter}`, convert: (input: string) => JSON.stringify([{ input }]),
  }), [initial, starter]);
  const [draft, save] = useDraft(seed, `${initial ? 'cases' : 'in'}:${starter}`, legacy);
  const cases = useMemo(() => {
    if (!initial) return [{ input: draft }];
    try {
      return parseCases(JSON.parse(draft)) ?? initial;
    } catch {
      return initial;
    }
  }, [draft, initial]);
  const [selected, select] = useState(0);
  const [records, setRecords] = useState<(RecordOfRun | undefined)[]>([]);
  const [running, setRunning] = useState<number | null>(null);
  const controller = useRef<AbortController | null>(null);
  useEffect(() => () => controller.current?.abort(), []);
  const active = Math.min(selected, cases.length - 1);
  const results = useMemo(() => cases.map((sample, i) => verdict(sample, source, records[i])), [cases, source, records]);
  const store = (next: Sample[]) => save(initial ? JSON.stringify(next) : next[0].input);
  const edit = (sample: Sample) => store(cases.map((c, i) => i === active ? sample : c));
  const add = () => {
    if (controller.current || cases.length >= MAX_CASES) return;
    store([...cases, { input: '' }]);
    select(cases.length);
  };
  const remove = () => {
    if (controller.current || cases.length < 2) return;
    store(cases.filter((_, i) => i !== active));
    setRecords((prev) => prev.filter((_, i) => i !== active));
    select(Math.min(active, cases.length - 2));
  };
  const stop = () => {
    controller.current?.abort();
    controller.current = null;
    setRunning(null);
  };
  const reset = () => {
    stop();
    save(seed);
    select(0);
    setRecords([]);
  };
  const execute = async (only?: number) => {
    if (controller.current) return;
    const request = new AbortController();
    controller.current = request;
    setRecords((prev) => cases.map((_, i) => only !== undefined && i !== only ? prev[i] : undefined));
    let failed = false;
    try {
      for (const [i, sample] of cases.entries()) {
        if (only !== undefined && i !== only) continue;
        setRunning(i);
        const start = performance.now();
        let result: RecordOfRun['result'];
        try {
          const raw = await run(source, sample.input, undefined, request.signal);
          result = { kind: 'output', ...ran(raw) };
        } catch (err) {
          result = { kind: 'error', message: (err as Error).message };
        }
        if (request.signal.aborted) return;
        const record = { source, input: sample.input, ms: performance.now() - start, result };
        setRecords((prev) => prev.map((v, index) => index === i ? record : v));
        const { status } = verdict(sample, source, record);
        if (!failed && (status === 'Fail' || status === 'Error')) {
          select(i);
          failed = true;
        }
        if (result.kind === 'error' || result.diagnostics.length) break;
      }
    } finally {
      if (controller.current === request) {
        controller.current = null;
        setRunning(null);
      }
    }
  };
  const current = results[active];
  const result = running === active ? { kind: 'running' } as const : current.result ?? { kind: 'idle' } as const;
  return { cases, results, current, result, active, select, edit, add, remove, execute, running, stop, reset };
}
