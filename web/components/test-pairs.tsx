import { Expand, X } from 'lucide-react';
import { Dialog } from 'radix-ui';
import { ItemPosition, pageRange, Pagination } from './ui/pagination';
import { useLayoutEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import type { Samples } from './use-samples';
import { MAX_CASES } from '@/lib/cases';
import { cn } from '@/lib/utils';
import type { Multitest } from '@/lib/multitest';
import { bandStyle } from './test-bands';

function FullText({ label, text }: { label: string; text: string }) {
  const field = useRef<HTMLTextAreaElement>(null);
  const [message, setMessage] = useState('');
  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setMessage(`${label} copied`);
    } catch {
      field.current?.select();
      setMessage('Copy blocked. Text selected for manual copy.');
    }
  }
  return <div className="flex min-h-0 min-w-0 flex-col gap-1">
    <div className="flex items-center gap-2 text-sm font-medium">{label}
      <span role="status" className="text-xs text-muted-foreground">{message}</span>
      <Button className="ml-auto" variant="ghost" size="sm" onClick={copy} disabled={!text}>Copy {label.toLowerCase()}</Button>
    </div>
    <Textarea ref={field} readOnly aria-label={`Full ${label.toLowerCase()}`} value={text} placeholder={`No ${label.toLowerCase()}`}
      className="min-h-24 grow resize-none font-mono" />
  </div>;
}

function Preview({ text, empty }: { text: string; empty: string }) {
  if (!text) return <em className="text-muted-foreground">{empty}</em>;
  // Clamp the actual DOM payload as well as the row height. Never split a surrogate pair.
  const head = Array.from(text.slice(0, 8192)).slice(0, 4096).join('');
  return <span className="line-clamp-[20] whitespace-pre-wrap break-words pr-2 font-mono text-base md:text-xs">
    {head}{head.length < text.length && '…'}
  </span>;
}

const pageSize = 50;

export function TestPairs({ samples, batch, building }: { samples: Samples; batch: Multitest; building: boolean }) {
  const { iterations, prefix } = batch;
  const { mismatch, test: index, selectTest: select } = samples;
  const { start, end } = pageRange(index, iterations.length, pageSize);
  const selectedRow = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const row = selectedRow.current;
    const list = row?.parentElement;
    if (!row || !list) return;
    const top = row.offsetTop;
    if (top < list.scrollTop || top + row.offsetHeight > list.scrollTop + list.clientHeight)
      list.scrollTop = top - Math.max(0, (list.clientHeight - row.offsetHeight) / 2);
  }, [index]);
  const item = iterations[index];
  const atLimit = samples.cases.length >= MAX_CASES;
  const disabled = building || samples.running !== null || !item.complete || prefix === undefined || atLimit;
  const extract = () => samples.extract(item);
  const action = atLimit ? 'Case limit reached' : 'Extract as case';
  return (
    <section aria-label="Multitest" className="mt-3 space-y-1">
      <div className="flex flex-wrap items-center gap-1">
        <ItemPosition item="Test" index={index} count={iterations.length} capped={iterations.length === 4096} onSelect={select} />
        <Dialog.Root>
          <Dialog.Trigger asChild><Button variant="ghost" size="xs"><Expand />View full test</Button></Dialog.Trigger>
          <Dialog.Portal>
            <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
            <Dialog.Content tabIndex={0} className="fixed left-1/2 top-1/2 z-50 flex max-h-[90dvh] w-[min(94vw,52rem)] overflow-auto -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-xl border bg-popover p-4 text-popover-foreground shadow-lg">
              <div className="flex items-center justify-between">
                <Dialog.Title className="font-semibold">Test {index + 1} of {iterations.length}</Dialog.Title>
                <Dialog.Close asChild><Button size="icon-sm" variant="ghost" aria-label="Close test"><X /></Button></Dialog.Close>
              </div>
              <Dialog.Description className="text-sm text-muted-foreground">
                {item.complete ? 'Input and output for this test only, without setup or the test count.' : 'Stopped mid-test. Only the data read and written so far is shown.'}
              </Dialog.Description>
              <div className="grid min-h-64 grid-rows-2 gap-3 md:min-h-36 md:grid-cols-2 md:grid-rows-1">
                <FullText label="Input" text={item.input} />
                <FullText label="Output" text={item.output} />
              </div>
              <div className="flex justify-end">
                <Button className="w-full sm:w-auto" disabled={disabled} onClick={extract}>{action}</Button>
              </div>
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
        <Button variant="outline" size="xs" disabled={disabled} onClick={extract}>{action}</Button>
      </div>
      {!item.complete && <p className="text-muted-foreground">Stopped mid-test. Only the input read so far is shown.</p>}
      {prefix === undefined && <p className="text-muted-foreground">Could not identify the test count safely.</p>}
      <div className="overflow-hidden rounded-md border" role="group" aria-label="Matched input and output">
        <div className="grid grid-cols-[5ch_1fr_1fr] bg-card p-2 text-muted-foreground">
          <span>#</span><span>Input</span><span>Output</span>
        </div>
        <div tabIndex={0} className="relative max-h-[min(25rem,55dvh)] overflow-auto [scrollbar-color:var(--muted-foreground)_transparent]">
          {iterations.slice(start, end).map((part, row) => {
            const i = row + start;
            return (
              <button key={i} ref={index === i ? selectedRow : undefined} type="button" aria-pressed={index === i} aria-label={`Test ${i + 1}: ${part.complete ? 'select' : 'incomplete'}`}
                onClick={() => select(i)} data-test-index={i}
                className={cn('grid w-full grid-cols-[5ch_minmax(0,1fr)_minmax(0,1fr)] items-start border-t p-2 text-left focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring',
                  bandStyle(i, index, false),
                  i === mismatch && 'text-destructive')}>
                <span className="tabular-nums">{i + 1}{i === mismatch && ' !'}</span>
                <Preview text={part.input} empty="No input" />
                <Preview text={part.output} empty="No output" />
              </button>
            );
          })}
        </div>
      </div>
      <Pagination item="test" count={iterations.length} size={pageSize} index={index} onSelect={select} />
    </section>
  );
}
