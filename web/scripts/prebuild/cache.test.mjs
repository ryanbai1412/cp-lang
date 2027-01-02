import { spawnSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { covers, dependencies, hashFiles, record, recorded, repo, scriptClosure, undeclared, web } from './cache.mjs';
import { playInputs, playStages, stages } from './stages.mjs';
import { syncGenerated } from '../sync-generated.mjs';

let dir, rel;
beforeEach(() => {
  dir = mkdtempSync(join(web, '.prebuild-test-'));
  rel = relative(repo, dir);
  mkdirSync(join(dir, 'sub'));
  writeFileSync(join(dir, 'a.cp'), 'a');
  writeFileSync(join(dir, 'sub/b.cp'), 'b');
  writeFileSync(join(dir, 'sub/c.md'), 'c');
});
afterEach(() => rmSync(dir, { recursive: true, force: true }));

describe('prebuild cache', () => {
  it('updates the watched reference without replacing unchanged pages or retaining deleted ones', () => {
    const staging = join(dir, 'staging');
    const pages = join(dir, 'docs');
    for (const modules of [['old', 'same'], ['new', 'same']]) {
      mkdirSync(join(staging, 'std'), { recursive: true });
      for (const name of modules) writeFileSync(join(staging, 'std', name), name);
      writeFileSync(join(staging, 'index'), modules.join(','));
      const same = join(pages, 'std/same');
      const before = statSync(same, { throwIfNoEntry: false });
      syncGenerated(staging, pages);
      expect(readdirSync(join(pages, 'std')).sort()).toEqual(modules);
      expect(readFileSync(join(pages, 'index'), 'utf8')).toBe(modules.join(','));
      if (before) expect(statSync(same).ino).toBe(before.ino);
    }
  });

  it('builds reference pages, search and hover data in preview with verification reserved for publishing', () => {
    const preview = playStages.find((s) => s.name === 'gen-ref');
    expect(preview.args).toEqual(['--preview']);
    expect(preview.outputs).toEqual(expect.arrayContaining([
      'web/content/docs/ref', 'web/generated/search-entries.json', 'web/public/std-docs',
    ]));
    expect(stages.find((s) => s.name === 'gen-ref').args ?? []).not.toContain('--preview');
  });

  it('recovers from an interrupted cache write without replacing a good record on failure', () => {
    const name = `test-${process.pid}`;
    const file = join(web, 'node_modules/.cache/prebuild', `${name}.json`);
    try {
      record(name, { key: 'first' });
      writeFileSync(file, '{"key":');
      expect(recorded(name)).toBeNull();
      record(name, { key: 'second' });
      expect(() => record(name, { key: 1n })).toThrow();
      expect(recorded(name)).toEqual({ key: 'second' });
    } finally {
      rmSync(file, { force: true });
    }
  });

  it('limits loader edits to the browser stage', () => {
    const affected = (file) => playStages.filter((s) => covers(s.inputs, join(repo, file))).map((s) => s.name);
    expect(affected('crates/cpl-wasm/js/cpl.js')).toEqual(['wasm']);
    expect(affected('crates/cpl-wasm/src/lib.rs')).toEqual(['wasm', 'gen-ref', 'gen-tools', 'gate']);
    expect(affected('web/content/docs/guides/recipes.mdx')).toEqual(['gen-ref']);
    expect(affected('web/content/landing/hero/input.in')).toEqual(['gate']);
  });

  it('tracks imported files without treating directory URLs as scripts', () => {
    const entry = join(dir, 'main.mjs');
    const helper = join(dir, 'sub/helper.mjs');
    writeFileSync(entry, "import { root } from './sub/helper.mjs';");
    const worker = join(dir, 'worker.mjs');
    writeFileSync(worker, '');
    // Match the repo URL in doc-layout. A bare '../' never enters the URL matcher.
    writeFileSync(helper, `
      export const root = new URL('../../', import.meta.url);
      export const worker = new URL('../worker.mjs', import.meta.url);
    `);
    expect(scriptClosure(entry)).toEqual(new Set([entry, helper, worker]));
  });

  it('covers a directory, a suffix pattern, and honours exclusions in order', () => {
    expect(covers([rel], join(dir, 'sub/c.md'))).toBe(true);
    expect(covers([`${rel}/**/*.cp`], join(dir, 'sub/c.md'))).toBe(false);
    expect(covers([`${rel}/**/*.cp`], join(dir, 'sub/b.cp'))).toBe(true);
    expect(covers([rel, `!${rel}/sub`], join(dir, 'sub/b.cp'))).toBe(false);
    expect(covers([rel, `!${rel}/sub`], join(dir, 'a.cp'))).toBe(true);
  });

  it('changes its hash when a covered file changes, and only then', () => {
    const specs = [`${rel}/**/*.cp`];
    const before = hashFiles(specs);
    writeFileSync(join(dir, 'sub/c.md'), 'not an input');
    expect(hashFiles(specs)).toBe(before);
    writeFileSync(join(dir, 'sub/b.cp'), 'b2');
    expect(hashFiles(specs)).not.toBe(before);
    writeFileSync(join(dir, 'sub/new.cp'), 'n');
    const added = hashFiles(specs);
    rmSync(join(dir, 'sub/new.cp'));
    expect(hashFiles(specs)).not.toBe(added);
  });

  it('names a read outside the declared inputs, but not the stage code or the way to an input', () => {
    const stage = { name: 'facts', inputs: [`${rel}/sub`], outputs: [] };
    const reads = [dir, join(dir, 'sub/b.cp'), join(dir, 'a.cp'), join(web, 'scripts/facts.mjs'), join(repo, 'node_modules/x'), '/etc/hosts'];
    expect(undeclared(stage, reads)).toEqual([`${rel}/a.cp`]);
  });

  it('traces the files a stage reads and the paths it passes to a child process', () => {
    const trace = join(dir, 'trace');
    const tracer = pathToFileURL(fileURLToPath(new URL('./trace-reads.mjs', import.meta.url))).href;
    const code = `import fs from 'node:fs'; import { execFileSync } from 'node:child_process';
      fs.readFileSync(${JSON.stringify(join(dir, 'a.cp'))});
      execFileSync('cat', [${JSON.stringify(join(dir, 'sub/b.cp'))}]);`;
    const r = spawnSync(process.execPath, ['--import', tracer, '--input-type=module', '-e', code], { env: { ...process.env, PREBUILD_TRACE: trace } });
    expect(r.status).toBe(0);
    const seen = readFileSync(trace, 'utf8').split('\n');
    expect(seen).toContain(join(dir, 'a.cp'));
    expect(seen).toContain(join(dir, 'sub/b.cp'));
  });

  it('reuses the snippet gate across generated reference pages but still checks runnable inputs', () => {
    const { inputs } = stages.find((s) => s.name === 'gate');
    const reads = (name) => covers(inputs, join(web, 'content/docs/ref', name));
    expect(reads('std/seq.md')).toBe(false);
    expect(reads('meta.json')).toBe(false);
    expect(reads('std/meta.json')).toBe(false);
    for (const file of ['sample.mdx', 'std/sample.cp', 'tests.json', 'example.in', 'example.out']) expect(reads(file)).toBe(true);
  });

  it('keeps the preview offline and watches compiler and page inputs outside Next', () => {
    expect(playStages.map((s) => s.name)).not.toContain('downloads');
    expect(stages.map((s) => s.name)).toContain('downloads');
    const watched = (path) => covers([...playInputs], join(repo, path));
    for (const path of ['crates/cpl-wasm/js/cpl.js', 'std/a.cp', 'web/content/landing/hero/a.in', 'web/content/landing/play/triangle.cp'])
      expect(watched(path)).toBe(true);
    for (const path of ['web/app/global.css', 'web/app/play/page.tsx', 'web/generated/play-status.json', 'dist/wasm/cpl.wasm'])
      expect(watched(path)).toBe(false);
  });

  it('isolates playground results and invalidates them on example and compiler edits', () => {
    const preview = playStages.find((s) => s.name === 'gate');
    const publish = stages.find((s) => s.name === 'gate');
    expect(preview.args).toEqual(['--landing']);
    expect(publish.args).toBeUndefined();
    for (const output of preview.outputs) expect(covers(publish.outputs, join(repo, output))).toBe(false);
    for (const file of ['content/landing/hero/a.cp', 'content/landing/hero/a.in', 'content/landing/hero/a.out'])
      expect(covers(preview.inputs, join(web, file))).toBe(true);
    expect(covers(preview.inputs, join(repo, 'crates/cpl-check/src/lib.rs'))).toBe(true);
    for (const stage of playStages) expect(covers(stage.inputs, join(web, 'app/global.css'))).toBe(false);
  });

  it('runs a stage after every stage whose outputs it reads', () => {
    const deps = dependencies(stages);
    const after = (name) => deps.get(name).map((s) => s.name);
    expect(after('gate')).toEqual(expect.arrayContaining(['wasm', 'gen-ref', 'practice']));
    expect(after('facts')).toEqual(expect.arrayContaining(['gen-ref', 'releases']));
    expect(after('wasm')).toEqual([]);
  });

  it('fails on stages that read each other\'s outputs', () => {
    const a = { name: 'a', inputs: [`${rel}/x`], outputs: [`${rel}/y`] };
    const b = { name: 'b', inputs: [`${rel}/y/z`], outputs: [`${rel}/x`] };
    expect(() => dependencies([a, b])).toThrow('a -> b -> a');
    expect(dependencies([a, { ...b, outputs: [] }]).get('b').map((s) => s.name)).toEqual(['a']);
  });
});
