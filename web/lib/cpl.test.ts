import { pathToFileURL } from 'node:url';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ran } from './cpl';

const base = { kind: 'ran', stdout: '', stdoutLossy: false, truncated: false, stderr: '', steps: 10, status: 'exit', exitCode: 0 } as const;

describe('a run as the site shows it', () => {
  it('is ok when the program exits with 0', () => {
    expect(ran({ ...base, stdout: '42\n' })).toEqual({ stdout: '42\n', stderr: '', ok: true, diagnostics: [] });
  });

  it('cannot pass a sample with truncated or lossy output', () => {
    expect(ran({ ...base, truncated: true }).ok).toBe(false);
    expect(ran({ ...base, stdoutLossy: true }).ok).toBe(false);
  });

  it('names a trap and its line on stderr', () => {
    const location = { uri: 'untitled:run.cp', range: { start: { line: 1, character: 6 }, end: { line: 1, character: 10 } } };
    const r = ran({ ...base, status: 'trap', exitCode: undefined, trap: { code: 'R0201', message: 'index 5 out of range', location } });
    expect(r).toMatchObject({ ok: false, stderr: 'error[R0201]: index 5 out of range at line 2' });
  });

  it('says a run stopped at the step limit, and output that was cut or not UTF-8', () => {
    const r = ran({ ...base, status: 'limit', limit: 'steps', truncated: true, stdoutLossy: true, stderr: 'warn\n' });
    expect(r.stderr.split('\n')).toEqual([
      'warn',
      'cpl: the output was cut at the output limit',
      'cpl: the output was not UTF-8; bytes that were not are shown as U+FFFD',
      'cpl: the program was stopped after 10 steps (the step limit)',
    ]);
    expect(r.ok).toBe(false);
  });

  it("is the build's diagnostics when the program doesn't build", () => {
    const d = { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, severity: 1, code: 'E0302', source: 'cpl', message: 'm' } as const;
    expect(ran({ kind: 'diagnostics', diagnostics: [d] })).toEqual({ stdout: '', stderr: '', ok: false, diagnostics: [d] });
  });
});

describe('run', () => {
  beforeEach(() => {
    vi.resetModules();
    vi.stubGlobal('location', { origin: pathToFileURL(`${__dirname}/testing`).href });
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  // cpl.ts with its shim loaded, then a run that never ends and fake timers.
  async function hanging() {
    const cpl = await import('./cpl');
    vi.stubGlobal('fakeRun', () => ({ result: Promise.resolve(base), cancel: () => {} }));
    await cpl.run('warm');
    const cancel = vi.fn();
    vi.stubGlobal('fakeRun', () => ({ result: new Promise(() => {}), cancel }));
    vi.useFakeTimers();
    return { ...cpl, cancel };
  }

  it('stops a run that outlasts the time limit, as a timeout', async () => {
    const { run, RUN_MS, cancel } = await hanging();
    const seen = expect(run('while true:\n    pass\n')).rejects.toMatchObject({ kind: 'timeout' });
    await vi.advanceTimersByTimeAsync(RUN_MS);
    await seen;
    expect(cancel).toHaveBeenCalled();
  });

  it('cancels the run in progress on stop()', async () => {
    const { run, stop, cancel } = await hanging();
    void run('x').catch(() => {});
    await vi.advanceTimersByTimeAsync(0);
    stop();
    expect(cancel).toHaveBeenCalled();
  });

  it('stops while the compiler loads without launching a worker', async () => {
    const { run } = await import('./cpl');
    const start = vi.fn();
    vi.stubGlobal('fakeRun', start);
    const controller = new AbortController();
    const pending = run('x', '', undefined, controller.signal);
    controller.abort();
    await expect(pending).rejects.toMatchObject({ name: 'AbortError' });
    expect(start).not.toHaveBeenCalled();
  });
});
