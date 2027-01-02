import { useLayoutEffect, useRef, type RefObject } from 'react';
import type { Multitest } from '@/lib/multitest';
import { cn } from '@/lib/utils';

export function bandColor(index: number, selected: number) {
  if (index === selected) return 'rounded-sm bg-sky-500/25 underline decoration-sky-600 dark:decoration-sky-300';
  return index % 2 ? 'bg-foreground/[0.075]' : undefined;
}

// Move only this pane, never the document or the editor alongside it.
export function revealTest(pane: HTMLElement, test: number) {
  const target = pane.querySelector(`[data-test-index="${test}"]`);
  const rect = target?.getClientRects()[0];
  if (!rect) return;
  const top = rect.top - pane.getBoundingClientRect().top;
  if (top < 0 || top + rect.height > pane.clientHeight) pane.scrollTop += top - pane.clientHeight / 3;
}

/** A noninteractive paint layer. The native textarea still owns editing, IME, selection and undo. */
export function InputBands({ field, batch, test, value, typography }: {
  field: RefObject<HTMLTextAreaElement | null>; batch: Multitest; test: number; value: string; typography: string;
}) {
  const mirror = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const input = field.current, layer = mirror.current;
    if (!input || !layer) return;
    const sync = () => { layer.scrollTop = input.scrollTop; };
    const resize = () => {
      layer.style.width = `${input.clientWidth}px`;
      layer.style.height = `${input.clientHeight}px`;
      sync();
    };
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(input);
    input.addEventListener('scroll', sync);
    return () => { observer.disconnect(); input.removeEventListener('scroll', sync); };
  }, [field]);
  useLayoutEffect(() => {
    const input = field.current, layer = mirror.current;
    if (!input || !layer) return;
    if (document.activeElement === input) return;
    revealTest(layer, test);
    input.scrollTop = layer.scrollTop;
  }, [field, batch, test]);
  const parts = [];
  let pos = 0;
  for (const [i, item] of batch.iterations.entries()) {
    if (pos < item.inputStart) parts.push(value.slice(pos, item.inputStart));
    parts.push(<span key={i} data-test-index={i} className={bandColor(i, test)}>{item.input}</span>);
    pos = item.inputStart + item.input.length;
  }
  return <div aria-hidden="true" ref={mirror} className={cn(typography,
    'pointer-events-none absolute top-px left-px overflow-hidden px-3 py-2 whitespace-pre-wrap text-transparent [overflow-wrap:break-word] forced-colors:hidden')}>
    {parts}{value.slice(pos)}{'\u200b'}
  </div>;
}
