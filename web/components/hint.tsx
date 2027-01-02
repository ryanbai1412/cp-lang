'use client';

import type { ReactElement } from 'react';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';

import { Shortcut } from '@/components/ui/shortcut';

/** An icon button's name and shortcut, shown on hover and focus. */
export function Hint({ label, shortcut, children }: { label: string; shortcut?: string; children: ReactElement }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent sideOffset={5}>
        {label}
        {shortcut && <span className="ml-2 opacity-80"><Shortcut combo={shortcut} /></span>}
      </TooltipContent>
    </Tooltip>
  );
}
