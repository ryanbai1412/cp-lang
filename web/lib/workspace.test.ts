import { describe, expect, it } from 'vitest';
import { backup, contest, folder, linkProblem, mark, merge, place, readBackup, revisions, solution } from './workspace';

describe('contest workspace', () => {
  it('groups attempts across both CF URLs and keeps the accepted source after a move', () => {
    const p = linkProblem('cf 2065c2');
    expect(linkProblem('https://codeforces.com/problemset/problem/2065/C2').id).toBe(p.id);
    expect(linkProblem('https://codeforces.com/contest/2065/problem/C2?locale=en').id).toBe(p.id);
    expect(() => linkProblem('javascript:alert(1)')).toThrow();
    const dir = folder('Upsolve');
    const a = { ...solution('C.cp'), source: 'print(42)', problem: p.id };
    const solved = mark({ ...p, queued: true }, 'Solved', a);
    const moved = place({ [dir.id]: dir }, { ...a, source: '' }, dir.id, 'C2.cp');
    expect(moved.problem).toBe(solved.id);
    expect(solved.accepted?.source).toBe('print(42)');
    expect(solved.queued).toBe(false);
    expect(contest({ [p.id]: solved }, '2065', 'C1 C2').filter(e => e.kind === 'problem')).toHaveLength(1);
  });
  it('rejects collisions, cycles and invalid backups', () => {
    const a = folder('A');
    const b = folder('B', a.id);
    const tree = { [a.id]: a, [b.id]: b };
    expect(() => place(tree, a, b.id, 'new')).toThrow();
    expect(() => place(tree, solution('a'), '', 'a')).toThrow();
    expect(() => readBackup(backup({ [b.id]: b }))).toThrow();
    expect(() => readBackup(backup({ x: { ...solution('C'), cases: [] } }))).toThrow();
  });
  it('merges independent work and preserves both sides of an edit/delete conflict', () => {
    const a = solution('a.cp');
    const b = solution('b.cp');
    const base = revisions({ a, b });
    const local = { [a.id]: { ...a, source: 'new', rev: 'L' }, [b.id]: b };
    const remote = { [a.id]: { ...a, rev: 'R', trashed: true }, [b.id]: { ...b, rev: 'R', brute: 'slow' } };
    const { items, conflicts } = merge(local, remote, base);
    expect(conflicts).toMatchObject([{ source: 'new', trashed: false }]);
    expect(items[b.id]).toMatchObject({ brute: 'slow' });
    expect(items[a.id].trashed).toBe(true);
    expect(readBackup(backup(items))).toEqual(items);
    expect(merge(items, remote, revisions(remote)).conflicts).toEqual([]);
  });
});
