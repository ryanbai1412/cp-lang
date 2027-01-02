'use client';

import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useState } from 'react';
import { Hint } from '@/components/hint';
import { Button } from './button';

/** Zero-based item indices throughout; only the controls display one-based numbers. */
export function pageRange(index: number, count: number, size: number) {
  const start = Math.floor(index / size) * size;
  return { start, end: Math.min(start + size, count) };
}

type Position = { index: number; count: number; item: string; onSelect: (index: number) => void };

export function ItemPosition({ index, count, item, onSelect, capped }: Position & { capped?: boolean }) {
  const [draft, setDraft] = useState<string>();
  const name = item.toLowerCase();
  return <form className="mr-auto flex items-center gap-1 text-xs tabular-nums" onSubmit={event => {
    event.preventDefault();
    if (draft !== undefined) onSelect(Number(draft) - 1);
    setDraft(undefined);
  }}>
    <Button type="button" variant="ghost" size="icon-sm" aria-label={`Previous ${name}`} disabled={!index}
      onClick={() => onSelect(index - 1)}><ChevronLeft /></Button>
    <label className="flex items-center gap-1 font-medium">{item}
      <input type="number" inputMode="numeric" enterKeyHint="go" min={1} max={count} required
        aria-label={`${item} number`} value={draft ?? index + 1}
        onChange={e => setDraft(e.target.value)} onFocus={e => e.target.select()}
        onBlur={() => setDraft(undefined)}
        onKeyDown={e => {
          if (e.key === 'Escape') { e.preventDefault(); setDraft(undefined); e.currentTarget.blur(); }
        }}
        style={{ width: `${Math.max(4, String(count).length + 2)}ch` }}
        className="h-8 appearance-textfield rounded-md border border-input bg-background text-center text-base outline-none focus-visible:ring-2 focus-visible:ring-ring md:text-xs [&::-webkit-inner-spin-button]:appearance-none" />
    </label>
    <span className="text-muted-foreground">of {count}{capped && '+'}</span>
    <Button type="button" variant="ghost" size="icon-sm" aria-label={`Next ${name}`} disabled={index + 1 === count}
      onClick={() => onSelect(index + 1)}><ChevronRight /></Button>
  </form>;
}

export function Pagination({ index, count, size, item, onSelect }: Position & { size: number }) {
  const { start, end } = pageRange(index, count, size);
  if (count <= size) return null;
  return <nav aria-label={`${item} pagination`} className="flex justify-center text-xs">
    <div className="flex items-center gap-1">
      <Hint label="Previous page">
        <Button type="button" variant="ghost" size="icon-sm" aria-label="Previous page" disabled={!start}
          onClick={() => onSelect(start - size)}><ChevronLeft /></Button>
      </Hint>
      <span aria-live="polite" aria-atomic="true" className="tabular-nums">{start + 1}–{end} of {count}</span>
      <Hint label="Next page">
        <Button type="button" variant="ghost" size="icon-sm" aria-label="Next page" disabled={end === count}
          onClick={() => onSelect(end)}><ChevronRight /></Button>
      </Hint>
    </div>
  </nav>;
}
