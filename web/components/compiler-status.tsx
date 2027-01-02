'use client';

import { useEffect, useState } from 'react';
import type { JobPhase } from '@/lib/cpl';

const labels = {
  queued: 'Waiting for compiler…',
  wasm: 'Loading compiler (WASM)…',
  starting: 'Starting compiler…',
  running: 'Compiling and running…',
  building: 'Building C++…',
} satisfies Record<JobPhase, string>;

// Delay once per operation, not once per phase or case.
export function useDelayedBusy(busy: boolean) {
  const [visible, show] = useState(false);
  useEffect(() => {
    if (!busy) {
      show(false);
      return;
    }
    const timer = setTimeout(() => show(true), 200);
    return () => clearTimeout(timer);
  }, [busy]);
  return busy && visible;
}

export function CompilerStatus({ phase }: { phase?: JobPhase }) {
  return useDelayedBusy(true) ? <CompilerPhase phase={phase} /> : null;
}

export function CompilerPhase({ phase, number }: { phase?: JobPhase; number?: number }) {
  return <span className="text-xs font-sans text-muted-foreground">
    {number !== undefined && `Case ${number} · `}{phase ? labels[phase] : 'Loading compiler…'}
  </span>;
}
