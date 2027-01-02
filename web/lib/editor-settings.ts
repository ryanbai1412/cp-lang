import { useSyncExternalStore } from 'react';

export const choices = {
  keymap: ['VS Code', 'Vim', 'Emacs'],
  fontSize: [11, 12, 13, 14, 15, 16, 17, 18, 20, 22, 24],
  tabWidth: [2, 4, 8],
  wrap: [false, true],
  numbers: [false, true],
  inlayHints: [false, true],
  parameterHints: [false, true],
  methodParentheses: [false, true],
  formatOnSave: [false, true],
  lineWidth: [60, 80, 100, 120, 160, 200],
  widthGuide: [false, true],
  multitest: [false, true],
} as const;

export type Settings = { [K in keyof typeof choices]: typeof choices[K][number] };
export const defaults: Settings = {
  keymap: 'VS Code', fontSize: 13, tabWidth: 4, wrap: false, numbers: true,
  inlayHints: false, parameterHints: true, methodParentheses: true, formatOnSave: false,
  lineWidth: 100, widthGuide: false, multitest: true,
};

const key = 'cp-editor-settings';
type Snapshot = { values: Settings; issue?: 'storage' | 'invalid' };
const initial: Snapshot = { values: defaults };
let current: Snapshot | undefined;
const listeners = new Set<() => void>();

function parse(raw: string) {
  try {
    const data = JSON.parse(raw);
    if (data?.version !== 1) return null;
    const values = { ...defaults };
    for (const k of Object.keys(choices) as (keyof Settings)[]) {
      if (!Object.hasOwn(data, k)) continue;
      if (!(choices[k] as readonly unknown[]).includes(data[k])) return null;
      Object.assign(values, { [k]: data[k] });
    }
    return { values, data };
  } catch {
    return null;
  }
}

export const encodeSettings = (values: Settings) => JSON.stringify({ version: 1, ...values });
export const decodeSettings = (raw: string) => parse(raw)?.values;

function read(): Snapshot {
  try {
    const raw = localStorage.getItem(key);
    if (raw === null) return initial;
    const values = decodeSettings(raw);
    return values ? { values } : { values: defaults, issue: 'invalid' };
  } catch {
    return { values: defaults, issue: 'storage' };
  }
}

function publish(next: Snapshot) {
  current = next;
  listeners.forEach((notify) => notify());
}

function sync(event: StorageEvent) {
  if (event.key === key || event.key === null) publish(read());
}

function subscribe(notify: () => void) {
  if (!listeners.size) {
    window.addEventListener('storage', sync);
    if (!current?.issue) current = read();
  }
  listeners.add(notify);
  return () => {
    listeners.delete(notify);
    if (!listeners.size) window.removeEventListener('storage', sync);
  };
}

const snapshot = () => current ??= read();
export const useEditorSettings = () => useSyncExternalStore(subscribe, snapshot, () => initial);

export function updateSettings(patch: Partial<Settings>) {
  const previous = snapshot();
  let values = { ...previous.values, ...patch };
  try {
    const raw = localStorage.getItem(key);
    const stored = raw === null ? { values: defaults, data: {} } : parse(raw);
    // Don't overwrite a future version, even if it came from another tab.
    if (!stored) return publish({ values, issue: 'invalid' });
    if (!previous.issue) values = { ...stored.values, ...patch };
    localStorage.setItem(key, JSON.stringify({ ...stored.data, version: 1, ...values }));
  } catch {
    return publish({ values, issue: 'storage' });
  }
  publish({ values });
}
