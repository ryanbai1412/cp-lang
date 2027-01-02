import { describe, expect, it } from 'vitest';
import { firstDifference, MAX_CASES, parseCases, verdict, type CaseRun } from './cases';
import { matchCases } from './multitest';

describe('multitest boundaries', () => {
  it('keeps setup and whitespace, replacing only the count', () => {
    const batch = matchCases('7\n2\né\n\nb\n', '⭐\n', [
      { input: [4, 7], output: [0, 4], complete: true },
      { input: [7, 10], output: [4, 4], complete: true },
    ], true)!;
    expect(batch.prefix + batch.iterations[1].input).toBe('7\n1\n\nb\n');
    expect(batch.iterations[0].output).toBe('⭐\n');
    expect(batch.iterations[1].outputStart).toBe(2);
    expect(batch.iterations[1].output).toBe('');
  });

  it('leaves numeric setup alone for EOF and rejects split characters', () => {
    expect(matchCases('7\na', '', [{ input: [2, 3], output: [0, 0], complete: true }], false)?.prefix).toBe('7\n');
    expect(matchCases('é', '', [{ input: [0, 1], output: [0, 0], complete: false }], false)).toBeUndefined();
  });
});

describe('grading a recorded run', () => {
  const record: CaseRun = {
    source: 'program', input: 'case', ms: 1,
    result: { kind: 'output', stdout: '1 \r\n2\n\n', ok: true, diagnostics: [], stderr: '' },
  };
  const sample = { input: 'case', expected: '1\n2' };

  it('practice ignores line endings and trailing space but preserves tokens and line breaks', () => {
    expect(verdict('exact-lines', sample, 'program', record).status).toBe('Pass');
    for (const expected of ['01\n2', '1 2', '1\n 2', '1\n\n2']) {
      expect(verdict('exact-lines', { ...sample, expected }, 'program', record).status).toBe('Fail');
      expect(verdict('decimal-tokens', { ...sample, expected }, 'program', record).status).toBe('Pass');
    }
  });

  it('rechecks changed expectations but never grades stale, absent or failed runs', () => {
    for (const policy of ['exact-lines', 'decimal-tokens'] as const) {
      expect(verdict(policy, sample, 'program').status).toBe('Idle');
      expect(verdict(policy, sample, 'edited', record).status).toBe('Stale');
      expect(verdict(policy, { ...sample, input: 'edited' }, 'program', record).status).toBe('Stale');
      expect(verdict(policy, { input: 'case' }, 'program', record).status).toBe('Done');
      expect(verdict(policy, { ...sample, expected: '' }, 'program', record).status).toBe('Fail');
      expect(verdict(policy, sample, 'program', { ...record, result: { kind: 'error', message: 'offline' } }).status).toBe('Error');
    }
  });
});

describe('sample comparison', () => {
  it('ignores whitespace and compares ordinary decimals without losing integer precision', () => {
    expect(firstDifference(' -0.00  +03.50\n0004', '0\t3.5 4\n')).toBeNull();
    expect(firstDifference('9007199254740993', '9007199254740992')).toMatchObject({ number: 1 });
    expect(firstDifference('1.00000000000000001', '1')).not.toBeNull();
    expect(firstDifference('NO', 'no')).not.toBeNull();
  });

  it('locates the first mismatch even in repeated or non-ASCII text', () => {
    expect(firstDifference('猫 猫 猫 2', '猫\t猫\n犬 3')).toEqual({ number: 3, expected: '猫', actual: '犬', offset: 4 });
    expect(firstDifference('a b', 'a ')).toEqual({ number: 2, expected: 'b', actual: undefined, offset: 2 });
    expect(firstDifference('', '  x')).toEqual({ number: 1, expected: undefined, actual: 'x', offset: 2 });
    expect(firstDifference('', '\n')).toBeNull();
  });

  it('rejects corrupted drafts and distinguishes empty expected output from no check', () => {
    expect(parseCases(Array(MAX_CASES).fill({ input: '' }))).toHaveLength(MAX_CASES);
    expect(parseCases(Array(MAX_CASES + 1).fill({ input: '' }))).toBeNull();
    for (const bad of [null, [], [null], [{ input: 1 }], [{ input: '', expected: false }]]) {
      expect(parseCases(bad)).toBeNull();
    }
    expect(parseCases([{ input: '1', extra: 'ignored' }, { input: '', expected: '' }]))
      .toEqual([{ input: '1' }, { input: '', expected: '' }]);
  });
});
