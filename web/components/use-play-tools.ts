'use client';

import { useEffect, useRef, useState } from 'react';
import { inspect } from '@/lib/stress';
import type { StressPlan } from '@/lib/cpl';
import { useDelayedBusy } from './compiler-status';

export type PlayTools = ReturnType<typeof usePlayTools>;

// Both panels share the same run worker with Tests and Copy C++. Keep a
// job alive only while its panel is visible, even between consecutive runs.
export function usePlayTools(source?: string) {
  const [latest, setLatest] = useState<{ source: string; plan: StressPlan }>();
  const plan = latest?.plan;
  const [planError, setPlanError] = useState('');
  useEffect(() => {
    if (source === undefined) return;
    const job = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const result = await inspect(source, job.signal);
        if (job.signal.aborted) return;
        setLatest({ source, plan: result });
        setPlanError('');
      } catch (error) {
        if (!job.signal.aborted) setPlanError((error as Error).message);
      }
    }, 180);
    return () => { clearTimeout(timer); job.abort(); };
  }, [source]);
  const [panel, setPanel] = useState<'Tests' | 'Stress' | 'Debug'>('Tests');
  const [target, setTarget] = useState('');
  const [busy, setBusy] = useState(false);
  const pending = useDelayedBusy(busy);
  const active = useRef<AbortController | null>(null);
  useEffect(() => () => active.current?.abort(), []);

  function stop() {
    active.current?.abort();
    active.current = null;
    setBusy(false);
  }

  function select(next: typeof panel) {
    if (panel === next) return;
    stop();
    setPanel(next);
  }

  async function start(task: (signal: AbortSignal) => Promise<void>, error: (message: string) => void) {
    if (active.current) return;
    const job = new AbortController();
    active.current = job;
    setBusy(true);
    try {
      await task(job.signal);
    } catch (e) {
      if (!job.signal.aborted) error((e as Error).message);
    } finally {
      if (active.current === job) {
        active.current = null;
        setBusy(false);
      }
    }
  }
  const choices = plan?.choices ?? [];
  const alt = choices.find(choice => choice.name === target) ?? choices[0];
  return { plan, planError, inspecting: latest?.source !== source, choices, alt, pending, setTarget, panel, busy, select, start, stop };
}
