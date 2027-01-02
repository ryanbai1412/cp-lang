import { useRef, useState, type KeyboardEvent, type MouseEvent } from 'react';

export const rowLayout = 'flex w-full min-w-0 select-none items-center gap-2 rounded-md px-2 py-2 text-left lg:py-1.5';

export function useSelection() {
  const list = useRef<HTMLDivElement>(null);
  const anchor = useRef('');
  const [ids, setIds] = useState<Set<string>>();
  const rows = () => Array.from(list.current?.querySelectorAll<HTMLButtonElement>('[data-entry]') ?? []);
  const visible = () => rows().map(el => el.dataset.entry!);

  function clear() {
    anchor.current = '';
    setIds(undefined);
  }

  function choose(event: MouseEvent | KeyboardEvent, id: string) {
    const toggle = event.metaKey || event.ctrlKey;
    if (!ids && !toggle && !event.shiftKey) {
      anchor.current = id;
      return false;
    }
    const next = new Set(ids);
    if (event.shiftKey) {
      const order = visible();
      const from = Math.max(0, order.indexOf(anchor.current));
      const to = order.indexOf(id);
      if (!toggle) next.clear();
      for (const key of order.slice(Math.min(from, to), Math.max(from, to) + 1)) next.add(key);
    } else {
      anchor.current = id;
      if (next.has(id)) next.delete(id);
      else next.add(id);
    }
    setIds(next);
    return true;
  }

  function navigate(event: KeyboardEvent, row: HTMLButtonElement) {
    const buttons = rows();
    const index = buttons.indexOf(row);
    const id = row.dataset.entry!;
    let target: HTMLButtonElement | undefined;
    switch (event.key) {
      case 'ArrowDown': target = buttons[index + 1]; break;
      case 'ArrowUp': target = buttons[index - 1]; break;
      case 'Home': target = buttons[0]; break;
      case 'End': target = buttons.at(-1); break;
      case 'ArrowLeft':
        if (!ids && row.getAttribute('aria-expanded') === 'true') row.click();
        else target = buttons.find(button => button.dataset.entry === row.dataset.parent);
        break;
      case 'ArrowRight':
        if (!ids && row.getAttribute('aria-expanded') === 'false') row.click();
        else if (buttons[index + 1]?.dataset.parent === id) target = buttons[index + 1];
        break;
      case ' ':
        if (ids || event.ctrlKey || event.metaKey || event.shiftKey) choose(event, id);
        else {
          anchor.current = id;
          setIds(new Set([id]));
        }
        break;
      default: return;
    }
    event.preventDefault();
    if (!target) return;
    if (event.shiftKey) {
      if (!ids || !anchor.current) anchor.current = id;
      choose(event, target.dataset.entry!);
    } else if (!ids) anchor.current = target.dataset.entry!;
    target.focus();
  }

  function selectAll() {
    setIds(new Set(visible()));
  }

  return { list, ids, choose, navigate, clear, selectAll, start: () => setIds(new Set<string>()) };
}
