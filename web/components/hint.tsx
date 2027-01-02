'use client';

import type { ReactElement } from 'react';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';

const mac = () => typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

/** `Mod` is ⌘ on a Mac and Ctrl elsewhere; `Alt` is Option. */
export const keys = (combo: string) =>
  mac() ? combo.replace(/Mod\+?/g, '⌘').replace(/Alt/g, 'Option') : combo.replace(/Mod/g, 'Ctrl');

/** An icon button's name and shortcut, shown on hover and focus. */
export function Hint({ label, shortcut, children }: { label: string; shortcut?: string; children: ReactElement }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent sideOffset={5}>
        {label}
        {shortcut && <kbd className="ml-2 font-sans opacity-80" suppressHydrationWarning>{keys(shortcut)}</kbd>}
      </TooltipContent>
    </Tooltip>
  );
}
