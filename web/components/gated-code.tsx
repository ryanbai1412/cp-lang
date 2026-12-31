import type { ReactNode } from 'react';
import { LiveCode } from '@/components/live-code';
import { gate } from '@/lib/gate';

export function GatedCode({ fence, ...block }: { fence: string; source: string; stdin: string; children: ReactNode }) {
  const result = gate[fence];
  return result?.status === 'runs' ? <LiveCode {...block} ran={result.ran} /> : block.children;
}
