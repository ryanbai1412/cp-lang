import { useSyncExternalStore } from 'react';
import course from './course.json';
import { quickstartIndex } from './quickstart-index';

const exercises = course.flatMap((chapter) => chapter.exercises);
const known = new Set([...exercises, ...quickstartIndex].map(({ slug }) => slug));
const prefix = 'cp-solved:';
type Progress = { solved: ReadonlySet<string>; temporary: boolean };
const initial: Progress = { solved: new Set(), temporary: false };
const unsaved = new Set<string>();
const listeners = new Set<() => void>();
let current: Progress | undefined;

export function decodeProgress(raw: string): string[] {
  const data = JSON.parse(raw);
  if (data?.version !== 1 || !Array.isArray(data.solved) || !data.solved.every((id: unknown) =>
    typeof id === 'string' && known.has(id))) throw new Error('Invalid Learn progress');
  return [...new Set<string>(data.solved)];
}

export function encodeProgress(solved: ReadonlySet<string>) {
  return JSON.stringify({ version: 1, solved: [...solved] });
}

export function nextExercise(solved: ReadonlySet<string>, chapter?: string) {
  const group = course.find((c) => c.slug === chapter);
  return (group?.exercises ?? exercises).find((p) => !solved.has(p.slug));
}

export function quickstartProgress(solved: ReadonlySet<string>) {
  const remaining = quickstartIndex.filter((lesson) => !solved.has(lesson.slug));
  return { count: quickstartIndex.length - remaining.length, next: remaining[0] };
}

export function practiceCount(solved: ReadonlySet<string>) {
  return exercises.filter((p) => solved.has(p.slug)).length;
}

function read(): Progress {
  // Keep the original per-problem keys. Concurrent accepts cannot overwrite each other.
  const solved = new Set(unsaved);
  try {
    for (const id of known) {
      if (localStorage.getItem(prefix + id) === '1') solved.add(id);
    }
    return { solved, temporary: unsaved.size > 0 };
  } catch {
    return { solved, temporary: true };
  }
}

function refresh() {
  current = read();
  listeners.forEach((notify) => notify());
}

function sync(event: StorageEvent) {
  if (event.key === null || event.key.startsWith(prefix)) refresh();
}

function subscribe(notify: () => void) {
  if (!listeners.size) {
    window.addEventListener('storage', sync);
    current = read();
  }
  listeners.add(notify);
  return () => {
    listeners.delete(notify);
    if (!listeners.size) window.removeEventListener('storage', sync);
  };
}

export const useProgress = () => useSyncExternalStore(subscribe, () => current ??= read(), () => initial);

export function recordSolved(ids: string[]) {
  for (const id of ids) {
    if (!known.has(id)) continue;
    try {
      localStorage.setItem(prefix + id, '1');
      unsaved.delete(id);
    } catch {
      unsaved.add(id);
    }
  }
  refresh();
}
