'use client';

import { useTheme } from 'next-themes';
import { Toaster as Sonner } from 'sonner';

export function Toaster() {
  const { resolvedTheme } = useTheme();
  return (
    <Sonner theme={resolvedTheme === 'dark' ? 'dark' : 'light'} position="bottom-right"
      visibleToasts={2} toastOptions={{
        classNames: {
          toast: '!border-border !bg-popover !text-popover-foreground !font-sans !shadow-md',
          description: '!text-muted-foreground',
        },
      }} />
  );
}
