import { describe, expect, it } from 'vitest';
import { backup, checkpoint, contest, folder, linkedContest, linkProblem, mark, merge, place, readBackup, revisions, solution } from './workspace';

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
  it('creates a mixed-judge contest and reuses linked problems', () => {
    const url = 'https://cses.fi/problemset/task/1068/';
    const p = linkProblem(url);
    expect(p.title).toBe('CSES 1068');
    const tasks = linkedContest({ [p.id]: p }, 'Practice', url + '\nhttps://atcoder.jp/contests/abc350/tasks/abc350_a');
    expect(tasks).toMatchObject([
      { kind: 'folder', name: 'Practice' },
      { kind: 'file', name: 'A.cp', problem: p.id },
      { kind: 'problem', title: 'AtCoder abc350_a' },
      { kind: 'file', name: 'B.cp', problem: tasks[2].id },
    ]);
    expect(() => linkedContest({}, 'Round', url + '\n' + url)).toThrow();
  });
  it('retains folder details through moves and backups and rejects unsafe links', () => {
    const parent = folder('Archive');
    const dir = { ...folder('Round'), tags: 'dp', notes: 'retry B', url: 'https://cses.fi/problemset/' };
    const moved = place({ [parent.id]: parent }, dir, parent.id, dir.name);
    const items = { [parent.id]: parent, [dir.id]: moved };
    expect(readBackup(backup(items))).toEqual(items);
    expect(() => readBackup(backup({ ...items, [dir.id]: { ...moved, url: 'file:///tmp' } }))).toThrow();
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
  it('reserves names per folder in merge order, including files rescued from trash', () => {
    const dir = folder('Keep');
    const trash = { ...folder('Gone'), trashed: true };
    const first = solution('A.cp');
    const second = solution('a.cp', trash.id);
    const nested = solution('a.cp', dir.id);
    const remote = { [first.id]: first, [dir.id]: dir, [trash.id]: trash };
    const local = { [second.id]: second, [nested.id]: nested };
    const { items } = merge(local, remote, {});
    expect(items[first.id]).toBe(first);
    expect(items[second.id]).toMatchObject({ name: 'a (2).cp', parent: '' });
    expect(items[second.id].rev).not.toBe(second.rev);
    expect(items[nested.id]).toBe(nested);
    expect(merge(items, remote, revisions(remote)).items).toEqual(items);
  });
  it('repairs cycles introduced by concurrent folder moves', () => {
    const a = folder('a');
    const b = folder('b');
    const base = revisions({ a, b });
    const local = { [a.id]: { ...a, parent: b.id, rev: 'L' }, [b.id]: b };
    const remote = { [a.id]: a, [b.id]: { ...b, parent: a.id, rev: 'R' } };
    const { items } = merge(local, remote, base);
    expect(items[a.id]).toMatchObject({ parent: '' });
    expect(items[b.id]).toMatchObject({ parent: a.id });
    expect(readBackup(backup(items))).toEqual(items);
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

it('keeps explicit checkpoints when rolling over autosaves', () => {
  let file = checkpoint({ ...solution('A.cp'), brute: 'print(1)' }, 'Checkpoint');
  for (let i = 0; i < 40; i++) file = checkpoint({ ...file, brute: String(i) }, 'Autosave');
  expect(file.history).toHaveLength(31);
  expect(file.history.at(-1)?.brute).toBe('print(1)');
});
