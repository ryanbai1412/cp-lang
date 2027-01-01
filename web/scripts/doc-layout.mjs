import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const repo = fileURLToPath(new URL('../../', import.meta.url));

// site/R26: every public std item's entry has the parts a reader needs: a summary, an
// example, and for a function its cost. An impl's methods count once, on their trait or
// type. An entry that lacks one is a gap, listed in doc-layout-gaps.tsv; the build fails on
// a gap the list lacks or a row whose entry is now whole; GEN_REF_WRITE=1 rewrites the list.
export function layoutGaps(std) {
  const required = {
    summary: () => true,
    example: (i) => i.kind !== 'type',
    cost: (i) => i.kind === 'fn',
  };
  const has = {
    summary: (i) => Boolean(i.summary),
    example: (i) => Boolean(i.examples?.length),
    cost: (i) => Boolean(i.facts?.cost),
  };
  const gaps = new Map();
  const kinds = new Set(['fn', 'struct', 'enum', 'trait', 'type']);
  const walk = (i, path) => {
    // Trait methods are marked public even when their owner has no reference entry.
    if (!i.public || i.kind === 'impl') return;
    const id = `${path}.${i.name}`;
    if (kinds.has(i.kind)) {
      const lacks = Object.keys(required).filter((p) => required[p](i) && !has[p](i));
      if (lacks.length) gaps.set(id, [...new Set([...(gaps.get(id) ?? []), ...lacks])]);
    }
    for (const m of i.members ?? []) walk(m, id);
  };
  for (const m of std.modules) for (const i of m.items) walk(i, m.name);
  return gaps;
}

export function checkLayout(std, write = false) {
  const gapsList = join(repo, 'web/doc-layout-gaps.tsv');
  const gaps = layoutGaps(std);
  const gapsHeader = '# std item\twhat its entry lacks (site/R26)';
  const gapsListed = new Map(
    (existsSync(gapsList) ? readFileSync(gapsList, 'utf8').split('\n') : [])
      .filter((l) => l.trim() && !l.startsWith('#'))
      .map((l) => l.split('\t'))
      .map(([id, lacks]) => [id, new Set(lacks.split(', '))]),
  );
  const newGaps = [...gaps].flatMap(([id, lacks]) => lacks.filter((p) => !gapsListed.get(id)?.has(p)).map((p) => `${id}: ${p}`));
  const filled = [...gapsListed].flatMap(([id, lacks]) => [...lacks].filter((p) => !gaps.get(id)?.includes(p)).map((p) => `${id}: ${p}`));
  if (write) {
    const rows = [...gaps].sort(([a], [b]) => a.localeCompare(b)).map(([id, lacks]) => `${id}\t${lacks.join(', ')}`);
    writeFileSync(gapsList, [gapsHeader, ...rows].join('\n') + '\n');
    console.log(`gen-ref: wrote ${rows.length} rows to ${gapsList.slice(repo.length)}`);
  }
  const gapCount = [...gaps.values()].reduce((n, l) => n + l.length, 0);
  console.log(`ref: layout: ${gapCount} missing parts across ${gaps.size} std items (listed in ${gapsList.slice(repo.length)})`);
  if (!write && newGaps.length)
    console.error(`gen-ref: ${newGaps.length} std entries lack a part ${gapsList.slice(repo.length)} doesn't list (site/R26: give each a summary, an example and, for a function, a cost):\n${newGaps.slice(0, 40).join('\n')}`);
  if (!write && filled.length)
    console.error(`gen-ref: ${filled.length} listed std doc gaps are filled; delete them (GEN_REF_WRITE=1):\n${filled.slice(0, 40).join('\n')}`);
  return write || (!newGaps.length && !filled.length);
}

// The commit hook runs without the site's dependencies. Build the compiler
// from this tree so it embeds exactly the std modules being checked.
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const json = execFileSync('cargo', ['run', '-q', '-p', 'cpl-cli', '--', 'doc', '--format', 'json', 'std'], {
    cwd: repo,
    encoding: 'utf8',
    maxBuffer: 64 << 20,
  });
  if (!checkLayout(JSON.parse(json))) process.exitCode = 1;
}
