'use client';

import { useSyncExternalStore } from 'react';

const subscribe = () => () => {};
const apple = () => /Mac|iPhone|iPad|iPod/.test(navigator.platform);

/** Mod follows the platform. Literal Ctrl bindings stay Control on macOS. */
export function useShortcut(combo: string) {
  const mac = useSyncExternalStore(subscribe, apple, () => false);
  return mac
    ? combo.replace('Mod+', '⌘').replace('Alt+', 'Option+')
    : combo.replace('Mod+', 'Ctrl+');
}

export function Shortcut({ combo }: { combo: string }) {
  return <kbd className="font-sans">{useShortcut(combo)}</kbd>;
}
