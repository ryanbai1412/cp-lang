import { useLayoutEffect, useRef, type RefObject } from 'react';
import { inputBands, wholeLines, type Multitest } from '@/lib/multitest';
import { cn } from '@/lib/utils';

// The input, its highlight layer and the output must use the same metrics.
export const sampleText = 'font-mono text-base md:text-xs';

// The textarea sits above its mirror. Let the browser hit-test wrapped text
// without replacing the native caret or measuring thousands of spans.
export function inputTest(field: HTMLTextAreaElement, x: number, y: number) {
  const layer = field.nextElementSibling;
  if (!layer) return;
  return document.elementsFromPoint(x, y).find(el => el.parentElement === layer)?.getAttribute('data-test-index');
}

export function HoverNumber() {
  return <span data-hover-number aria-hidden="true"
    className="w-[10ch] shrink-0 text-right whitespace-nowrap text-sky-800 tabular-nums dark:text-sky-300" />;
}

export function useTestHover(batch?: Multitest) {
  const panel = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const root = panel.current;
    if (!root || !batch) return;
    const labels = root.querySelectorAll('[data-hover-number]');
    let active: string | undefined;
    let matches: HTMLElement[] = [];
    let pointer: PointerEvent | undefined;
    const clear = () => {
      if (active === undefined) return;
      for (const label of labels) label.textContent = '';
      for (const node of matches) delete node.dataset.hovered;
      matches = [];
      active = undefined;
      pointer = undefined;
    };
    const move = (event: PointerEvent) => {
      const target = document.elementFromPoint(event.clientX, event.clientY);
      if (!target || !root.contains(target) || event.buttons || event.pointerType === 'touch') return clear();
      const index = target instanceof HTMLTextAreaElement
        ? inputTest(target, event.clientX, event.clientY)
        : target.closest<HTMLElement>('[data-test-index]')?.dataset.testIndex;
      if (index == null) return clear();
      if (active !== index) {
        clear();
        active = index;
        matches = Array.from(root.querySelectorAll<HTMLElement>(`[data-test-index="${index}"]`));
        for (const node of matches) node.dataset.hovered = '';
        for (const label of labels) label.textContent = `Test ${Number(index) + 1}`;
      }
      pointer = event;
    };
    const events = new AbortController();
    const { signal } = events;
    root.addEventListener('pointermove', move, { signal });
    root.addEventListener('pointerleave', clear, { signal });
    root.addEventListener('pointerdown', clear, { signal });
    window.addEventListener('scroll', () => { if (pointer) move(pointer); }, { capture: true, signal });
    window.addEventListener('keydown', clear, { signal });
    return () => { events.abort(); clear(); };
  }, [batch]);
  return panel;
}

export function bandStyle(index: number, selected: number, line: boolean) {
  return cn(line && 'block -mx-3 px-3',
    index === selected
      ? 'bg-sky-500/25 inset-shadow-[3px_0_var(--color-sky-600)]'
      : [index % 2 ? 'bg-foreground/[0.09]' : 'bg-foreground/[0.035]', 'data-hovered:bg-sky-500/15']);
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
export function InputBands({ field, batch, test, value }: {
  field: RefObject<HTMLTextAreaElement | null>; batch: Multitest; test: number; value: string;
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
  for (const { test: i, start, end } of inputBands(value, batch)) {
    if (pos < start) parts.push(value.slice(pos, start));
    if (start < end) parts.push(<span key={i} data-test-index={i} data-selected={test === i}
      className={bandStyle(i, test, wholeLines(value, start, end))}>{value.slice(start, end)}</span>);
    pos = end;
  }
  return <div aria-hidden="true" ref={mirror} className={cn(sampleText,
    'absolute top-px left-px overflow-hidden px-3 py-2 whitespace-pre-wrap text-transparent [overflow-wrap:break-word] forced-colors:hidden')}>
    {parts}{value.slice(pos)}{'\u200b'}
  </div>;
}
