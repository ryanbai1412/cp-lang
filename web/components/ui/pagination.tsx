'use client';

import { ArrowRight, ChevronLeft, ChevronRight } from 'lucide-react';
import { useRef } from 'react';
import { Hint } from '@/components/hint';
import { Button } from './button';

/** Zero-based item indices throughout; only the controls display one-based numbers. */
export function pageRange(index: number, count: number, size: number) {
  const start = Math.floor(index / size) * size;
  return { start, end: Math.min(start + size, count) };
}

export function Pagination({ index, count, size, item, onSelect }: {
  index: number; count: number; size: number; item: string; onSelect: (index: number) => void;
}) {
  const field = useRef<HTMLInputElement>(null);
  const { start, end } = pageRange(index, count, size);
  if (count <= size) return null;
  const jump = `Go to ${item}`;
  return <nav aria-label={`${item} pagination`} className="flex flex-wrap items-center justify-between gap-1 text-xs">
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
    <form className="flex items-center gap-1" onSubmit={event => {
      event.preventDefault();
      const input = field.current!;
      onSelect(input.valueAsNumber - 1);
      input.value = '';
    }}>
      <label className="flex items-center gap-2">{jump}
        <input ref={field} type="number" inputMode="numeric" enterKeyHint="go" min={1} max={count} required
          className="h-8 w-18 rounded-md border border-input bg-transparent px-1.5 text-base tabular-nums outline-none focus-visible:ring-2 focus-visible:ring-ring md:text-xs" />
      </label>
      <Button type="submit" variant="ghost" size="icon-sm" aria-label={jump}><ArrowRight /></Button>
    </form>
  </nav>;
}
