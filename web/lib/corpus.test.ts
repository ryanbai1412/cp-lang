import { join } from 'node:path';
import { afterEach, expect, it, vi } from 'vitest';

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllEnvs();
  vi.resetModules();
});

// Keep the real repository and corpus walker, but point the website at a
// sibling directory with no publishing artifacts, even on a warm checkout.
async function withoutGate(mode: string) {
  vi.stubEnv('NODE_ENV', mode);
  vi.stubEnv('CPL_PLAY_PREVIEW', '1');
  const root = join(process.cwd(), '..', 'web-without-gate');
  vi.spyOn(process, 'cwd').mockReturnValue(root);
  const { corpus } = await import('./corpus');
  return corpus();
}

it('lists real problems without claiming compiler verdicts in preview', async () => {
  const entries = await withoutGate('development');
  expect(entries.length).toBeGreaterThan(0);
  expect(entries.every((e) => e.spec && e.cpp && e.status === undefined)).toBe(true);
});

it('requires corpus gate results in production even with the preview flag set', async () => {
  await expect(withoutGate('production')).rejects.toThrow('corpus.json');
});
