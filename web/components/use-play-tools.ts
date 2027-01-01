'use client';

import { useEffect, useRef, useState } from 'react';

export type PlayTools = ReturnType<typeof usePlayTools>;

// Both panels share the same run worker with Tests and Copy C++. Keep a
// job alive only while its panel is visible, even between consecutive runs.
export function usePlayTools() {
  const [panel, setPanel] = useState<'Tests' | 'Stress' | 'Debug'>('Tests');
  const [busy, setBusy] = useState(false);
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
  return { panel, busy, select, start, stop };
}
