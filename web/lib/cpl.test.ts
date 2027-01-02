import { pathToFileURL } from 'node:url';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ran } from './cpl';

const base = { kind: 'ran', stdout: '', stdoutLossy: false, truncated: false, stderr: '', steps: 10, status: 'exit', exitCode: 0 } as const;

describe('a run as the site shows it', () => {
  it('is ok when the program exits with 0', () => {
    expect(ran({ ...base, stdout: '42\n' })).toEqual({ stdout: '42\n', stderr: '', ok: true, diagnostics: [] });
  });

  it('interleaves debug writes by byte position without changing either stream or swallowing a trap', () => {
    const stdout = 'é\n42\n', stderr = 'λ\nx\ntrap: bad input';
    const result = ran({ ...base, stdout, stderr, debugWrites: [[0, 3], [3, 5, 0]] });
    expect(result).toMatchObject({ stdout, stderr, transcript: {
      text: 'λ\né\nx\n42\n', logs: [{ start: 0, end: 2 }, { start: 4, end: 6, test: 0 }], remainder: 'trap: bad input',
    } });
    expect(ran({ ...base, stdout, stderr, debugWrites: [[1, 3]] }).transcript).toBeUndefined();
  });

  it('cannot pass a sample with truncated or lossy output', () => {
    expect(ran({ ...base, truncated: true }).ok).toBe(false);
    expect(ran({ ...base, stdoutLossy: true }).ok).toBe(false);
  });

  it('names a trap and its line on stderr', () => {
    const location = { uri: 'untitled:run.cp', range: { start: { line: 1, character: 6 }, end: { line: 1, character: 10 } } };
    const r = ran({ ...base, status: 'trap', exitCode: undefined, trap: { code: 'R0201', message: 'index 5 out of range', location } });
    expect(r).toMatchObject({ ok: false, stderr: 'error[R0201]: index 5 out of range at line 2' });
    const stderr = 'trap: R0201: line 2: index 5 out of range\nnote: locals: i = 5';
    expect(ran({ ...base, status: 'trap', stderr, trap: { code: 'R0201', message: 'index 5 out of range', location } }).stderr).toBe(stderr);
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
    vi.unstubAllEnvs();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  const cases = [{ input: 'one' }, { input: 'two' }, { input: 'three' }];

  it('continues after an input-specific trap, but not after a build or worker error', async () => {
    const { runCases } = await import('./run-cases');
    const started = vi.fn();
    const finished = vi.fn();
    const fake = vi.fn()
      .mockReturnValueOnce({ result: Promise.resolve({ ...base, status: 'trap' }), cancel: vi.fn() })
      .mockReturnValueOnce({ result: Promise.resolve({ kind: 'diagnostics', diagnostics: [] }), cancel: vi.fn() })
      .mockImplementation(() => { throw new Error('offline'); });
    vi.stubGlobal('fakeRun', fake);
    const { signal } = new AbortController();
    expect(await runCases('p', cases, signal, { started, finished })).toBe('diagnostics');
    expect(started.mock.calls).toEqual([[0], [1]]);
    expect(finished).toHaveBeenNthCalledWith(1, 0, expect.objectContaining({ result: expect.objectContaining({ ok: false }) }));
    expect(await runCases('p', cases, signal, { started, finished })).toBe('worker-error');
    expect(finished).toHaveBeenLastCalledWith(0, expect.objectContaining({ result: { kind: 'error', message: 'offline' } }));
    expect(fake).toHaveBeenCalledTimes(3);
  });

  it('drops a late answer after stop and reruns only the selected input at its original index', async () => {
    const { runCases } = await import('./run-cases');
    const request = new AbortController();
    const started = vi.fn();
    const finished = vi.fn();
    const cancel = vi.fn();
    const late = Promise.withResolvers<typeof base>();
    const entered = Promise.withResolvers<void>();
    vi.stubGlobal('fakeRun', () => {
      entered.resolve();
      return { result: late.promise, cancel };
    });
    const old = runCases('old', cases, request.signal, { started, finished });
    await entered.promise;
    request.abort();
    expect(cancel).toHaveBeenCalledOnce();
    vi.stubGlobal('fakeRun', () => ({ result: Promise.resolve(base), cancel }));
    await runCases('new', cases, new AbortController().signal, { only: 1, started, finished });
    late.resolve(base);
    await old;
    expect(started.mock.calls).toEqual([[0], [1]]);
    expect(finished).toHaveBeenCalledExactlyOnceWith(1, expect.objectContaining({ source: 'new', input: 'two' }));
  });

  // cpl.ts with its shim loaded, then a run that never ends and fake timers.
  async function hanging() {
    const cpl = await import('./cpl');
    vi.stubGlobal('fakeRun', () => ({ result: Promise.resolve(base), cancel: () => {} }));
    await cpl.run('warm');
    const job = Promise.withResolvers<never>();
    const cancel = vi.fn(() => job.reject({ kind: 'cancelled' }));
    vi.stubGlobal('fakeRun', () => ({ result: job.promise, cancel }));
    vi.useFakeTimers();
    return { ...cpl, cancel };
  }

  it('allows a slow preview worker to pass the site deadline but still stops a hung run', async () => {
    vi.stubEnv('NEXT_PUBLIC_PLAY_PREVIEW', '1');
    const { run, cancel } = await hanging();
    const seen = expect(run('x')).rejects.toMatchObject({ kind: 'timeout' });
    await vi.advanceTimersByTimeAsync(30_000);
    expect(cancel).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(30_000);
    await seen;
    expect(cancel).toHaveBeenCalledOnce();
  });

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
