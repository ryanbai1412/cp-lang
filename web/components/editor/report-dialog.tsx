'use client';

import { Dialog } from 'radix-ui';
import { Bug, X } from 'lucide-react';
import { type RefObject, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';

export function ReportButton({ command }: { command: RefObject<(() => void) | null> }) {
  return (
    <Button type="button" size="sm" variant="ghost" aria-label="Report editor issue"
      title="Report editor issue (Shift + Alt/Option + R)" aria-keyshortcuts="Alt+Shift+R"
      onMouseDown={e => e.preventDefault()} onClick={() => command.current?.()}>
      <Bug />
    </Button>
  );
}

export function ReportDialog({ snapshot, close, restore }: { snapshot: string; close: () => void; restore: () => void }) {
  const [note, setNote] = useState('');
  const [details, setDetails] = useState(snapshot);
  const [status, setStatus] = useState('');
  const preview = useRef<HTMLTextAreaElement>(null);
  const description = useRef<HTMLInputElement>(null);
  const text = note.trim() ? `${note.trim()}\n\n${details}` : details;

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setStatus('Copied. Paste it into your feedback.');
    } catch {
      setDetails(text);
      setNote('');
      setStatus('Clipboard unavailable. Copy the selected text or download it.');
      requestAnimationFrame(() => preview.current?.select());
    }
  }

  function download() {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }));
    link.download = 'cp-lang-report.txt';
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  }

  return (
    <Dialog.Root open onOpenChange={open => { if (!open) close(); }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-fd-overlay" />
        <Dialog.Content onOpenAutoFocus={e => { e.preventDefault(); description.current?.focus(); }}
          onCloseAutoFocus={e => { e.preventDefault(); restore(); }}
          className="fixed top-1/2 left-1/2 z-50 flex max-h-[90dvh] w-[min(38rem,94vw)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 overflow-auto rounded-xl border bg-background p-4 text-foreground shadow-xl">
          <div className="flex items-center justify-between">
            <Dialog.Title className="text-lg font-semibold">Report editor issue</Dialog.Title>
            <Dialog.Close asChild><Button size="sm" variant="ghost" aria-label="Close report"><X /></Button></Dialog.Close>
          </div>
          <Dialog.Description className="text-sm text-muted-foreground">
            Nothing is uploaded. Edit out any private code, input or output before sharing.
          </Dialog.Description>
          <form className="flex flex-col gap-3" onChange={() => setStatus('')}
            onSubmit={e => { e.preventDefault(); void copy(); }}>
            <input ref={description} className="rounded-md border px-3 py-2 text-sm" aria-label="What happened?"
              placeholder="What happened? (optional)" value={note} onChange={e => setNote(e.target.value)} />
            <Textarea ref={preview} className="h-[36dvh] font-mono text-xs" spellCheck={false}
              aria-label="Report details" value={details} onChange={e => setDetails(e.target.value)} />
            <div className="flex flex-wrap items-center gap-2">
              <Button type="submit" disabled={!text.trim()}>Copy report</Button>
              <Button type="button" variant="outline" disabled={!text.trim()} onClick={download}>Download</Button>
            </div>
            <p role="status" className="text-sm text-muted-foreground">{status || 'Press Enter in the note to copy. Esc to close.'}</p>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
