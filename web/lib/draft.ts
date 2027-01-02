'use client';

import { createContext, useContext, useEffect, useState } from 'react';
import type { Solution, Snapshot } from './workspace';

// site/R12 (handbook/guidelines/site-checklist.md): an edit survives a reload.
// A draft is kept per page and per starting text, so a changed starter or a
// different share link never brings back an edit made to something else.
export const draftHash = (s: string) => {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193);
  return (h >>> 0).toString(36);
};

export interface FileDraft {
  file: Solution;
  edit: (patch: Partial<Snapshot>) => void;
  session: { selected?: number; editor?: { json: { doc: string }; top: number } };
}
export const DraftContext = createContext<FileDraft | null>(null);

type Legacy = { initial: string; scope: string; convert: (value: string) => string };

export function useDraft(initial: string, scope = '', legacy?: Legacy, field?: 'source' | 'cases' | 'brute' | 'generator'): [string, (s: string) => void] {
  const file = useContext(DraftContext);
  const managed = !!file && !!field;
  const [value, setValue] = useState(initial);
  const [key, setKey] = useState<string | null>(null);
  useEffect(() => {
    if (managed) return;
    const keyFor = (text: string, scope: string) => `cp-draft:${location.pathname}:${scope}:${draftHash(text)}`;
    const k = keyFor(initial, scope);
    setKey(k);
    try {
      let saved = localStorage.getItem(k);
      if (legacy && saved === null && !location.hash && !location.pathname.startsWith('/p/')) {
        const old = keyFor(legacy.initial, legacy.scope);
        const previous = localStorage.getItem(old);
        if (previous !== null) {
          saved = legacy.convert(previous);
          localStorage.setItem(k, saved);
          localStorage.removeItem(old);
        }
      }
      setValue(saved ?? initial);
    } catch {
      setValue(initial);
    }
  }, [initial, scope, legacy, managed]);
  if (file && field) {
    if (field === 'cases') return [JSON.stringify(file.file.cases), text => file.edit({ cases: JSON.parse(text) })];
    return [file.file[field] ?? initial, text => file.edit({ [field]: text })];
  }
  const set = (s: string) => {
    setValue(s);
    if (!key) return;
    try {
      if (s === initial) localStorage.removeItem(key);
      else localStorage.setItem(key, s);
    } catch {
      // Storage full or blocked: the edit still works, it just won't survive a reload.
    }
  };
  return [value, set];
}
