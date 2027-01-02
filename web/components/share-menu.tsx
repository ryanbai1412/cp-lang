'use client';

import { useRef, useState } from 'react';
import { Share2 } from 'lucide-react';
import { Dialog } from 'radix-ui';
import { toast } from 'sonner';
import type { Sample } from '@/lib/cases';
import { compilerVersion } from '@/lib/cpl';
import { encodeShare } from '@/lib/share';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';

export function ShareMenu({ source, stdin, cases }: { source: string; stdin: string; cases?: Sample[] }) {
  const [busy, setBusy] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const [manual, setManual] = useState('');
  const fullLink = () => `${location.origin}/play#${encodeShare(source, stdin, cases)}`;
  const copy = async (url: string, kind: 'full' | 'short' | 'fallback', id?: string | number) => {
    try {
      await navigator.clipboard.writeText(url);
      if (kind === 'fallback') {
        toast.warning('Short link unavailable', { id, description: 'Copied the full link instead.' });
      } else {
        toast.success(kind === 'short' ? 'Short link copied' : 'Link copied', { id });
      }
    } catch {
      if (id !== undefined) toast.dismiss(id);
      setManual(url);
    }
  };
  const short = async () => {
    setBusy(true);
    const id = toast.loading('Creating short link…');
    try {
      const r = await fetch('/api/share', {
        method: 'POST',
        signal: AbortSignal.timeout(10000),
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ src: source, in: stdin, cases, version: compilerVersion.replace(/^cpl /, '') }),
      });
      if (!r.ok) throw new Error(r.statusText);
      const { url } = await r.json();
      const link = new URL(url, location.origin);
      if (link.origin !== location.origin || !link.pathname.startsWith('/p/')) throw new Error('Invalid link');
      await copy(link.href, 'short', id);
    } catch {
      // The full link needs no service (site/R17).
      await copy(fullLink(), 'fallback', id);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Dialog.Root open={!!manual} onOpenChange={(open) => { if (!open) setManual(''); }}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
          <Dialog.Content className="fixed left-1/2 top-1/2 z-50 grid w-[min(24rem,92vw)] -translate-x-1/2 -translate-y-1/2 gap-3 rounded-xl border bg-popover p-4 text-popover-foreground shadow-lg"
            onCloseAutoFocus={(e) => { e.preventDefault(); trigger.current?.focus(); }}>
            <Dialog.Title className="font-semibold">Copy link manually</Dialog.Title>
            <Dialog.Description className="text-sm text-muted-foreground">
              Clipboard unavailable. Copy the selected {manual.includes('/play#') ? 'full' : 'short'} link.
            </Dialog.Description>
            <input aria-label="Share link" className="min-w-0 rounded border p-2 text-base sm:text-sm"
              readOnly value={manual} onFocus={(e) => e.currentTarget.select()} />
            <Dialog.Close asChild><Button className="justify-self-end" size="sm">Done</Button></Dialog.Close>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button ref={trigger} size="sm" variant="outline" className="max-sm:w-8" title="Share">
            <Share2 /><span className="max-sm:sr-only">Share</span>
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-72 max-w-[94vw]">
          <div className="mb-1 border-b px-2 py-2">
            <p className="text-sm font-medium">Share a snapshot</p>
            <p className="text-xs leading-relaxed text-muted-foreground">Anyone with the link can see this file’s current code and tests. Later edits stay private.</p>
          </div>
          <DropdownMenuItem disabled={busy} className="flex-col items-start gap-0.5" onSelect={() => copy(fullLink(), 'full')}>
            Copy link
            <span className="text-xs text-muted-foreground">Code and tests stay in the URL.</span>
          </DropdownMenuItem>
          <DropdownMenuItem disabled={busy} className="flex-col items-start gap-0.5" onSelect={short}>
            Copy short link
            <span className="text-xs text-muted-foreground">Uploads code and tests to cp-lang.org.</span>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}
