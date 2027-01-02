'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import { Dialog } from 'radix-ui';
import { toast } from 'sonner';
import { build as buildCpp, formatDiagnostics, type BuildResult, type JobPhase, type LspDiagnostic } from '@/lib/cpl';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { CompilerStatus } from './compiler-status';
import { DiagnosticText } from './diagnostic-text';

type Built =
  | { kind: 'idle' }
  | { kind: 'building'; phase?: JobPhase }
  | (Extract<BuildResult, { kind: 'built' }> & { source: string; copied: boolean })
  | { kind: 'diagnostics'; diagnostics: LspDiagnostic[]; source: string }
  | { kind: 'error'; message: string; source: string };

export function useCopyCpp(program: string) {
  const [built, setBuilt] = useState<Built>({ kind: 'idle' });
  const [viewCpp, setViewCpp] = useState(false);
  const copyButton = useRef<HTMLButtonElement>(null);
  const copyToast = useRef<string | number>(undefined);
  useEffect(() => () => {
    if (copyToast.current !== undefined) toast.dismiss(copyToast.current);
  }, []);
  const copyCpp = useCallback(async () => {
    if (copyToast.current !== undefined) toast.dismiss(copyToast.current);
    setViewCpp(false);
    setBuilt({ kind: 'building' });
    try {
      const r = await buildCpp(program, phase => setBuilt({ kind: 'building', phase }));
      if (r.kind !== 'built') return setBuilt({ ...r, source: program });
      let copied = false;
      try {
        await navigator.clipboard.writeText(r.cpp);
        copied = true;
      } catch {
        // Clipboard access can be missing entirely or denied by the browser.
      }
      setBuilt({ ...r, source: program, copied });
      if (!copyButton.current) return;
      if (!copied) setViewCpp(true);
      else {
        const notify = r.fit === 'fits' ? toast.success : toast.warning;
        copyToast.current = notify('C++ copied', {
          description: sizeVerdict(r),
          action: { label: 'View code', onClick: () => setViewCpp(true) },
        });
      }
    } catch (e) {
      setBuilt({ kind: 'error', message: (e as Error).message, source: program });
    }
  }, [program]);

  return { built, viewCpp, setViewCpp, copyButton, copyCpp };
}

const kb = (bytes: number) => `${(bytes / 1024).toFixed(1)} KB`;

function sizeVerdict({ fit, bytes, limit, judge }: Extract<BuildResult, { kind: 'built' }>) {
  const on = judge.name === 'generic' ? '' : ` on ${judge.title}`;
  return fit === 'over'
    ? `${kb(bytes)}, over the ${kb(limit)} source limit${on}; the judge may refuse it.`
    : `${kb(bytes)} of the ${kb(limit)} source limit${on}.`;
}

export function Cpp({ built, source, open, onOpenChange, restoreFocus }: {
  built: Built; source: string; open: boolean; onOpenChange: (value: boolean) => void; restoreFocus: () => void;
}) {
  const line = 'border-b px-3 py-2 text-xs';
  if (built.kind === 'idle') return null;
  if (built.kind === 'building') return <span className="sr-only" role="status"><CompilerStatus phase={built.phase} /></span>;
  const stale = built.source !== source;
  if (stale && built.kind !== 'built') return null;
  if (built.kind === 'error') return <p className={cn(line, 'text-destructive')} role="status">{built.message}</p>;
  if (built.kind === 'diagnostics')
    return <pre tabIndex={0} className={cn(line, 'max-h-48 overflow-auto whitespace-pre-wrap break-words font-mono text-destructive')} role="status">
      {'Not built:\n'}<DiagnosticText text={formatDiagnostics(built.diagnostics)} />
    </pre>;
  return (
    <>
      {built.fit !== 'fits' && !stale && <p role="status" className={cn(line,
        built.fit === 'over' ? 'text-destructive' : 'text-amber-800 dark:text-amber-400')}>{sizeVerdict(built)}</p>}
      <Dialog.Root open={open} onOpenChange={onOpenChange}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
          <Dialog.Content className="fixed left-1/2 top-1/2 z-50 flex h-[80dvh] w-[min(56rem,94vw)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-xl border bg-popover p-4 text-popover-foreground shadow-lg"
            onCloseAutoFocus={e => { e.preventDefault(); restoreFocus(); }}>
            <Dialog.Title className="font-semibold">Generated C++</Dialog.Title>
            <Dialog.Description className="text-sm text-muted-foreground">
              {!built.copied && 'Clipboard unavailable. Copy the selected code. '}
              {sizeVerdict(built)}
              {stale && ' Your source has changed since this build.'}
            </Dialog.Description>
            <textarea readOnly aria-label="Generated C++" wrap="off" value={built.cpp}
              className="min-h-0 flex-1 resize-none rounded bg-muted p-3 font-mono text-base sm:text-xs"
              onFocus={e => { if (!built.copied) e.currentTarget.select(); }} />
            <Dialog.Close asChild><Button size="sm" className="self-end">Done</Button></Dialog.Close>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}
