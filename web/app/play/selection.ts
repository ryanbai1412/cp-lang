import { useRef, useState, type MouseEvent } from 'react';

export const rowLayout = 'flex w-full min-w-0 select-none items-center gap-2 rounded-md px-2 py-2 text-left lg:py-1.5';

export function useSelection() {
  const list = useRef<HTMLDivElement>(null);
  const anchor = useRef('');
  const [ids, setIds] = useState<Set<string>>();
  const visible = () => Array.from(list.current?.querySelectorAll<HTMLElement>('[data-entry]') ?? [], el => el.dataset.entry!);

  function clear() {
    anchor.current = '';
    setIds(undefined);
  }

  function choose(event: MouseEvent, id: string) {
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

  function selectAll() {
    setIds(new Set(visible()));
  }

  return { list, ids, choose, clear, selectAll, start: () => setIds(new Set<string>()) };
}
