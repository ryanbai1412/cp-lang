import { beforeEach, describe, expect, it, vi } from 'vitest';
import { run, type RunResult } from './cpl';
import { compare, generate, shrink, type Comparison } from './stress';

vi.mock('./cpl', async importOriginal => ({
  ...await importOriginal<typeof import('./cpl')>(),
  run: vi.fn(),
}));

const programs = { solution: 'solve', brute: 'check', generator: { helper: 'helper', body: 'gen' } };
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
  beforeEach(() => vi.mocked(run).mockReset());

  it('passes the exact generated text to both programs and uses Tests decimal comparison', async () => {
    vi.mocked(run).mockResolvedValueOnce(ok(' 2\n3 4\n')).mockResolvedValueOnce(ok('3.0 4')).mockResolvedValueOnce(ok('03\n4\n'));
    const input = await generate(programs.generator, 1412, signal);
    const result = await compare(programs, input, signal);
    expect(result.difference).toBeNull();
    expect(vi.mocked(run).mock.calls.map(([source, stdin, , , role]) => [source, stdin, role])).toEqual([
      ['helper\ngen', '1412 0\n\n', 'generator'],
      ['check', input, 'brute'],
      ['solve', input, undefined],
    ]);
  });

  it('never accepts a truncated or failed reference answer', async () => {
    vi.mocked(run).mockResolvedValueOnce({ ...ok('42'), truncated: true }).mockResolvedValueOnce(trap(1));
    await expect(compare(programs, '1', signal)).rejects.toThrow('Brute');
    await expect(compare(programs, '1', signal)).rejects.toThrow('Brute');
    expect(run).toHaveBeenCalledTimes(2);
  });

  it('rejects passes, invalid inputs and new traps while shrinking a mismatch', async () => {
    const candidates = ['0', '1', '2', '3'];
    vi.mocked(run).mockImplementation(async (source, input, _limits, _signal, role) => {
      if (role === 'generator') return ok(candidates.shift() ?? '7');
      if (role === 'brute') return input === '0' ? trap(1) : ok('1');
      return input === '2' ? trap(2) : ok(input!);
    });
    const original = await compare(programs, '9', signal);
    const results: Comparison[] = [];
    await shrink(programs, 0, original, signal, result => results.push(result));
    expect(results.map(r => r.input)).toEqual(['3']);
    expect(original.input).toBe('9');
  });

  it('keeps only the same trap site and propagates cancellation during shrinking', async () => {
    const request = new AbortController();
    const candidates = ['1', '2'];
    vi.mocked(run).mockImplementation(async (_, input, _limits, _signal, role) => {
      if (role === 'generator') return ok(candidates.shift() ?? '0');
      if (role === 'brute') return ok('0');
      return trap(input === '1' ? 3 : 2);
    });
    const original = await compare(programs, '9', signal);
    const results: Comparison[] = [];
    await expect(shrink(programs, 0, original, request.signal, result => {
      results.push(result);
      request.abort();
    })).rejects.toMatchObject({ name: 'AbortError' });
    expect(results.map(r => r.input)).toEqual(['2']);
  });
});
