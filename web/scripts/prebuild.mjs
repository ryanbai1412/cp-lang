// Runs the prebuild stages, PREBUILD_JOBS (default 2) at a time, each after
// every stage whose outputs it reads (the gate after the wasm it checks
// against), skipping each
// stage whose inputs and outputs are unchanged since its last successful run
// (prebuild/cache.mjs). Every stage declares what it reads; a run that reads
// a repo file outside its declaration fails, because a cache keyed on the
// declaration would serve stale output after that file changes.
// Then the timed stages run alone (stages.mjs `alone`). PREBUILD_CACHE=0
// runs every stage.
import { execFile, execFileSync, spawn } from 'node:child_process';
import { existsSync, readFileSync, rmSync } from 'node:fs';
import { promisify } from 'node:util';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { dependencies, hashFiles, record, recorded, saveMemo, stageKey, undeclared, web } from './prebuild/cache.mjs';
import { alone, playStages, stages as siteStages } from './prebuild/stages.mjs';
import { dist, verifyCopy, whyRebuild } from './browser-build.mjs';

// A stage that hangs fails by name instead of running into CI's job timeout
// with no log; each stage's time is printed so slow ones show.
const limit = Number(process.env.PREBUILD_STAGE_SECONDS ?? 420);
const useCache = process.env.PREBUILD_CACHE !== '0';
const tracer = pathToFileURL(join(web, 'scripts/prebuild/trace-reads.mjs')).href;
const play = process.argv[2] === '--play';
const stages = play ? playStages : siteStages;
const only = play ? [] : process.argv.slice(2);

if (play && !existsSync(join(web, 'node_modules/.bin/next')))
  throw new Error('dev:play needs web dependencies. Run pnpm install from the repository root.');

// Both native preview stages share one debug build on the first cache miss.
// Leave the event loop free to supervise the WASM build in parallel.
let previewBuild;
async function buildPreviewCli() {
  const cargo = promisify(execFile);
  const cwd = join(web, '..');
  console.log('dev:play: building cpl-cli');
  await cargo('cargo', ['build', '-q', '-p', 'cpl-cli'], { cwd });
  const { stdout } = await cargo('cargo', ['metadata', '--format-version', '1', '--no-deps'], { cwd });
  return join(JSON.parse(stdout).target_directory, 'debug', 'cpl');
}

async function run(stage) {
  const { name } = stage;
  const key = stage.always ? null : stageKey(stage);
  const cacheName = play && stage.cpl ? `play-${name}` : name;
  const last = recorded(cacheName);
  if (useCache && key && last?.key === key && last.outputs === hashFiles(stage.outputs)) {
    console.log(`prebuild: ${name} cached`);
    return;
  }
  if (play && stage.cpl) {
    previewBuild ??= buildPreviewCli();
    process.env.CPL = await previewBuild;
  }
  return new Promise((resolve, reject) => {
    const start = Date.now();
    const traceFile = join(tmpdir(), `prebuild-trace-${process.pid}-${name}`);
    rmSync(traceFile, { force: true });
    const env = { ...process.env, PREBUILD_TRACE: traceFile, NODE_OPTIONS: `${process.env.NODE_OPTIONS ?? ''} --import=${tracer}`.trim() };
    const p = spawn(process.execPath, [`scripts/${name}.mjs`, ...(stage.args ?? [])], { stdio: 'inherit', detached: true, env, cwd: web });
    const timer = setTimeout(() => {
      console.error(`prebuild: ${name} ran over ${limit} s; killing it`);
      process.kill(-p.pid, 'SIGKILL');
    }, limit * 1000);
    p.on('error', reject);
    p.on('exit', (code, signal) => {
      clearTimeout(timer);
      const took = ((Date.now() - start) / 1000).toFixed(1);
      console.log(`prebuild: ${name} ${took} s`);
      if (code !== 0) return reject(new Error(`prebuild: ${name} failed (${signal ?? code}) after ${took} s`));
      const bad = existsSync(traceFile) ? undeclared(stage, readFileSync(traceFile, 'utf8').split('\n').filter(Boolean)) : [];
      rmSync(traceFile, { force: true });
      if (bad.length)
        return reject(new Error(`prebuild: ${name} read ${bad.join(', ')}, which scripts/prebuild/stages.mjs does not list among its inputs`));
      if (key) {
        if (key !== stageKey(stage)) return reject(new Error(`${name} inputs changed during prebuild, rerun it`));
        record(cacheName, { key, outputs: hashFiles(stage.outputs) });
      }
      resolve();
    });
  });
}

const deps = dependencies(stages);
const selected = new Set(stages.filter((s) => !alone.includes(s.name) && (!only.length || only.includes(s.name))).map((s) => s.name));
// The stages that run `cpl` share one release build, made here once: gen-ref and
// the gate run thousands of programs, which a debug build can't do in `limit`.
if (!play && !process.env.CPL && stages.some((s) => s.cpl && (selected.has(s.name) || alone.includes(s.name)))) {
  const repo = join(web, '..');
  execFileSync('cargo', ['build', '-q', '--release', '-p', 'cpl-cli'], { cwd: repo, stdio: ['ignore', 'inherit', 'inherit'] });
  process.env.CPL = join(repo, 'target/release/cpl');
}
let free = Math.max(1, Number(process.env.PREBUILD_JOBS ?? 2));
const waiting = [];
const slot = async (f) => {
  if (free) free--;
  else await new Promise((r) => waiting.push(r));
  try {
    return await f();
  } finally {
    const next = waiting.shift();
    if (next) next();
    else free++;
  }
};
const runs = new Map();
const start = (stage) => {
  if (!runs.has(stage.name))
    runs.set(
      stage.name,
      (async () => {
        for (const d of deps.get(stage.name).filter((d) => selected.has(d.name)))
          await start(d).catch(() => {
            throw new Error(`prebuild: ${stage.name} skipped: ${d.name} failed`);
          });
        return slot(() => run(stage));
      })(),
    );
  return runs.get(stage.name);
};
const byName = new Map(stages.map((s) => [s.name, s]));
const results = await Promise.allSettled([...selected].map((n) => start(byName.get(n))));
// After the rest, even when one failed: a red docs stage must not hide
// whether the browser keeps stress parity.
for (const step of alone)
  if (!only.length || only.includes(step))
    await run(byName.get(step)).catch((e) => results.push({ status: 'rejected', reason: e }));
saveMemo();
const failed = results.filter((r) => r.status === 'rejected');
for (const f of failed) console.error(f.reason.message);
if (!failed.length && play) {
  for (const output of stages.flatMap((s) => s.outputs)) {
    if (!existsSync(join(web, '..', output))) throw new Error(`dev:play missing ${output} after prebuild`);
  }
}
if (!failed.length && selected.has('wasm')) {
  const stale = whyRebuild();
  if (stale) throw new Error(stale);
  verifyCopy(dist, join(web, 'public/wasm'));
}
process.exit(failed.length ? 1 : 0);
