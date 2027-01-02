import { beforeEach, describe, expect, it, vi } from 'vitest';
import { run, stressStep, type RunResult } from './cpl';
import { compare, runBrute, search, type Stats } from './stress';

vi.mock('./cpl', async importOriginal => ({
  ...await importOriginal<typeof import('./cpl')>(),
  run: vi.fn(),
  stressStep: vi.fn(),
}));

const job = { source: 'solve', target: 'slow', seed: 1412, count: 1 };
const ok = (stdout: string) => ({
  kind: 'ran', stdout, status: 'exit', steps: 1, stderr: '', truncated: false, stdoutLossy: false,
} as const);
const trap = (line: number): RunResult => {
  const start = { line, character: 0 };
  return { ...ok(''), status: 'trap', trap: {
    code: 'R1', message: 'bad index', location: { uri: 'test', range: { start, end: start } },
  } };
};

describe('Stress', () => {
  const signal = new AbortController().signal;
  const worker = vi.mocked(stressStep);
  const solution = vi.mocked(run);
  beforeEach(() => {
    worker.mockReset();
    solution.mockReset();
  });

  it('passes exact bytes to both entries and uses Tests decimal comparison', async () => {
    const input = ' 2\n3 4\n';
    worker.mockResolvedValueOnce(ok(input)).mockResolvedValueOnce(ok('3.0 4'));
    solution.mockResolvedValueOnce(ok('03\n4\n'));
    const receive = vi.fn();
    await search(job, signal, receive);
    expect(receive).toHaveBeenLastCalledWith(expect.objectContaining({ checked: 1, failures: [] }));
    expect(worker).toHaveBeenLastCalledWith('solve', { action: 'brute', name: 'slow' }, signal, input);
    expect(solution.mock.calls[0].slice(0, 2)).toEqual(['solve', input]);
  });

  it('never accepts a truncated or failed reference and can run just the brute', async () => {
    worker.mockResolvedValueOnce({ ...ok('42'), truncated: true }).mockResolvedValueOnce(trap(1)).mockResolvedValueOnce(ok('42'));
    await expect(compare(job, '1', signal)).rejects.toThrow('Brute');
    await expect(compare(job, '1', signal)).rejects.toThrow('Brute');
    await expect(runBrute(job, '1', signal)).resolves.toEqual({ input: '1', expected: '42' });
    expect(solution).not.toHaveBeenCalled();
  });

  it('rejects invalid candidates, passes and new traps while reducing a mismatch', async () => {
    const candidates = ['999', '0', '1', '2', '3'];
    worker.mockImplementation(async (_, step, _signal, input) =>
      step.action === 'generate' ? ok(candidates.shift() ?? '999') : input === '0' ? trap(1) : ok('1'));
    solution.mockImplementation(async (_, input) => input === '2' ? trap(2) : ok(input!));
    const updates: Stats[] = [];
    await search(job, signal, data => updates.push(data));
    expect(updates.at(-1)).toMatchObject({ failures: [{ input: '3', original: { input: '999' } }] });
    expect(updates[0]).toMatchObject({ failures: [{ input: '999' }] });
  });

  it('keeps only the same trap site and propagates cancellation during shrinking', async () => {
    const controller = new AbortController();
    const candidates = ['999', '1', '2'];
    worker.mockImplementation(async (_, step) => step.action === 'generate' ? ok(candidates.shift() ?? '0') : ok('0'));
    solution.mockImplementation(async (_, input) => trap(input === '1' ? 3 : 2));
    const results: string[] = [];
    await expect(search(job, controller.signal, data => {
      if (data.failures[0]?.original) {
        results.push(data.failures[0].input);
        controller.abort();
      }
    })).rejects.toMatchObject({ name: 'AbortError' });
    expect(results).toEqual(['2']);
  });

  it('rechecks the exact failure before drawing, then caps additional distinct failures', async () => {
    worker.mockImplementation(async (_, step) => step.action === 'generate' ? ok(String(step.index)) : ok('1'));
    solution.mockResolvedValueOnce(ok('1')).mockResolvedValue(ok('2'));
    const receive = vi.fn();
    await search({ ...job, replay: 'saved\n', count: 0 }, signal, receive);
    expect(worker.mock.calls[0][3]).toBe('saved\n');
    expect(receive).toHaveBeenLastCalledWith(expect.objectContaining({
      checked: 6, distinct: 6, rechecked: true, failures: expect.arrayContaining([expect.objectContaining({ input: '5' })]),
    }));
  });
});
