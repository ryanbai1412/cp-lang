'use client';

import { Dialog } from 'radix-ui';
import { Bug, X } from 'lucide-react';
import { type RefObject, useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { hashPattern } from '@/worker/share';

export function ReportButton({ command }: { command: RefObject<(() => void) | null> }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button type="button" size="sm" variant="ghost" aria-label="Report editor issue" aria-keyshortcuts="Alt+Shift+R"
          onMouseDown={e => e.preventDefault()} onClick={() => command.current?.()}>
          <Bug />
        </Button>
      </TooltipTrigger>
      <TooltipContent sideOffset={5}>
        Report editor issue <kbd className="ml-2 font-sans opacity-80">
          {typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform) ? 'Shift+Option+R' : 'Shift+Alt+R'}
        </kbd>
      </TooltipContent>
    </Tooltip>
  );
}

class ReportError extends Error {}

async function publish(text: string, signal: AbortSignal) {
  const response = await fetch('/api/report', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(text),
    signal: AbortSignal.any([signal, AbortSignal.timeout(10_000)]),
  });
  if (response.status === 413) throw new ReportError('Report exceeds 64 KB. Shorten it or download it.');
  if (response.status === 429) throw new ReportError('Too many shares. Try again in a minute or download the report.');
  if (!response.ok) throw new Error();
  const { id } = await response.json();
  if (typeof id !== 'string' || !hashPattern.test(id)) throw new Error();
  signal.throwIfAborted();
  return `${location.origin}/r/${id}`;
}

async function copyLink(link: Promise<string>) {
  try {
    // Safari needs the write to start in the key or click handler, before the upload completes.
    if (navigator.clipboard?.write && typeof ClipboardItem !== 'undefined') {
      const text = link.then(url => new Blob([url], { type: 'text/plain' }));
      await Promise.all([text, navigator.clipboard.write([new ClipboardItem({ 'text/plain': text })])]);
    } else {
      await navigator.clipboard.writeText(await link);
    }
    return true;
  } catch {
    return false;
  }
}

export function ReportDialog({ snapshot, close, restore }: { snapshot: string; close: () => void; restore: () => void }) {
  const [note, setNote] = useState('');
  const [details, setDetails] = useState(snapshot);
  const [status, setStatus] = useState('');
  const [manual, setManual] = useState('');
  const [busy, setBusy] = useState(false);
  const upload = useRef<AbortController | null>(null);
  useEffect(() => () => upload.current?.abort(), []);
  const description = useRef<HTMLInputElement>(null);
  const text = note.trim() ? `${note}\n\n${details}` : details;

  async function copy() {
    if (busy || !text.trim()) return;
    setBusy(true);
    setStatus('Creating link…');
    const controller = new AbortController();
    upload.current = controller;
    try {
      const link = publish(text, controller.signal);
      const [url, copied] = await Promise.all([link, copyLink(link)]);
      setManual(copied ? '' : url);
      setStatus(copied ? 'Report link copied.' : 'Clipboard unavailable. Copy the selected link.');
    } catch (error) {
      setStatus(error instanceof ReportError ? error.message : 'Could not create a link. Try again or download the report.');
    } finally {
      setBusy(false);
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
          onCloseAutoFocus={e => {
            e.preventDefault();
            // Radix defers this callback; the user may already be typing elsewhere.
            if (document.activeElement === document.body) restore();
          }}
          className="fixed top-1/2 left-1/2 z-50 flex max-h-[90dvh] w-[min(38rem,94vw)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 overflow-auto rounded-xl border bg-background p-4 text-foreground shadow-xl">
          <div className="flex items-center justify-between">
            <Dialog.Title className="text-lg font-semibold">Report editor issue</Dialog.Title>
            <Dialog.Close asChild><Button size="sm" variant="ghost" aria-label="Close report"><X /></Button></Dialog.Close>
          </div>
          <Dialog.Description className="text-sm text-muted-foreground">
            Anyone with the link can read this report. Remove private details before copying the link.
            Download keeps it on your device.
          </Dialog.Description>
          <form className="flex flex-col gap-3" onChange={() => { setStatus(''); setManual(''); }}
            onSubmit={e => { e.preventDefault(); void copy(); }}>
            <input ref={description} readOnly={busy} className="rounded-md border px-3 py-2 text-sm" aria-label="What happened?"
              placeholder="What happened? (optional)" value={note} onChange={e => setNote(e.target.value)} />
            <Textarea readOnly={busy} className="h-[36dvh] font-mono text-xs" spellCheck={false}
              aria-label="Report details" value={details} onChange={e => setDetails(e.target.value)} />
            <div className="flex flex-wrap items-center gap-2">
              <Button type="submit" disabled={busy || !text.trim()}>Copy report link</Button>
              <Button type="button" variant="outline" disabled={!text.trim()} onClick={download}>Download</Button>
            </div>
            <p role="status" className="text-sm text-muted-foreground">{status || 'Enter in the note copies the link. Esc to close.'}</p>
            {manual && <input autoFocus readOnly aria-label="Report link" className="rounded-md border px-3 py-2 text-sm"
              value={manual} onFocus={e => e.currentTarget.select()} />}
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
