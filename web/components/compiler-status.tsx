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
export function CompilerStatus({ phase, number }: { phase?: JobPhase; number?: number }) {
  const [visible, show] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => show(true), 200);
    return () => clearTimeout(timer);
  }, []);
  if (!visible) return null;
  return <span className="text-xs font-sans text-muted-foreground">
    {number !== undefined && `Case ${number} · `}{phase ? labels[phase] : 'Loading compiler…'}
  </span>;
}
