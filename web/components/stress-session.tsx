'use client';

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from './ui/select';
import { firstDifference } from '@/lib/cases';
import type { StressTarget } from '@/lib/cpl';
import type { Draw } from '@/lib/stress';
import { DiagnosticText } from './diagnostic-text';

export function TargetPicker({ choices, value, onChange, disabled }: {
  choices: StressTarget[];
  value: string;
  onChange: (name: string) => void;
  disabled: boolean;
}) {
  if (choices.length < 2) return null;
  const selected = choices.find(match => match.name === value);
  const uniqueTarget = choices.filter(match => match.of === selected?.of).length === 1;
  return <div className="flex min-w-0 items-center gap-3 text-sm">
    <span className="text-muted-foreground">Target</span>
    <Select value={value} onValueChange={onChange} disabled={disabled}>
      <SelectTrigger size="sm" aria-label="Brute target" className="min-w-0 flex-1">
        <SelectValue><span className="truncate font-mono text-xs">{uniqueTarget ? selected?.of : value}</span></SelectValue>
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        {choices.map(({ of, name }) => (
          <SelectItem key={name} value={name}>
            <span className="truncate font-mono text-xs">{of} vs {name}</span>
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  </div>;
}

export const block = 'rounded-md bg-muted px-3 py-2 font-mono text-sm overflow-auto max-h-32';

export function Answers({ draw, saved }: { draw: Draw; saved?: string }) {
  const { actual, expected, trap } = draw;
  if (expected === undefined) return null;
  const diff = actual === undefined ? null : firstDifference(expected, actual);
  const verdict = trap ? 'Solution trapped' : actual === undefined ? 'Brute output'
    : diff ? 'Outputs differ · token ' + diff.number : 'Outputs agree';
  function answer(name: string, value: string, error?: string) {
    const matches = saved !== undefined && !error && !firstDifference(saved, value);
    return <div className="min-w-0 space-y-1">
      <div className="text-xs text-muted-foreground">{name}{matches ? ' · matches expected' : ''}</div>
      <pre tabIndex={0} className={block}>{error ? <DiagnosticText text={error} /> : value || 'Empty output'}</pre>
    </div>;
  }
  return <div className="space-y-2">
    <strong role="status" className={'text-sm font-medium ' + (trap || diff ? 'text-destructive' : '')}>{verdict}</strong>
    <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,8rem),1fr))] gap-2">
      {actual !== undefined && answer('Solution', actual, trap)}
      {answer('Brute', expected)}
    </div>
  </div>;
}
