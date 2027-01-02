'use client';

import { useEffect, useRef, useState } from 'react';
import type { JobPhase } from '@/lib/cpl';
import type { Sample } from '@/lib/cases';
import { runCases, type CaseEvents } from '@/lib/run-cases';

type Batch = Omit<CaseEvents, 'started' | 'progress'> & { begin: () => void; complete?: () => void };

export function useCaseRunner(source: string, cases: readonly Sample[]) {
  const active = useRef<AbortController | null>(null);
  const [phase, setPhase] = useState<JobPhase>();
  const [running, setRunning] = useState<number | null>(null);
  useEffect(() => () => active.current?.abort(), []);

  function stop() {
    active.current?.abort();
    active.current = null;
    setRunning(null);
  }

  async function execute({ only, begin, finished, complete }: Batch, inputs: readonly Sample[] = cases) {
    if (active.current) return;
    const request = new AbortController();
    active.current = request;
    try {
      setPhase(undefined);
      begin();
      const outcome = await runCases(source, inputs, request.signal, {
        only, started: setRunning, finished,
        progress(next) { if (!request.signal.aborted) setPhase(next); },
      });
      if (!request.signal.aborted && outcome !== 'worker-error') complete?.();
    } finally {
      if (active.current === request) {
        active.current = null;
        setRunning(null);
      }
    }
  }

  return { execute, running, phase, stop };
}
