// Enforces site/R1 (handbook/guidelines/site-checklist.md).
// The snippet gate: every CP Lang program on the site gets its status from
// `cpl check` and `cpl run`, never by hand. Both are asked of long-lived `cpl lsp`
// servers (`cpl/run` checks, then runs), which check std once where each process
// would check it again; the local library walkthrough runs through the CLI. `runs`: it checks and `cpl run`
// runs it (matching `.out` when given). `checks`: it passes the checker but
// does not run yet. There is no spec status: a program the compiler doesn't
// accept yet is a checker or std bug to fix, not a page to publish, so a
// `*.spec.cp` file or a `status=spec` fence fails the gate.
// A practice problem's ref.cp must also pass every test in its tests.json.
// Pages take their programs from content/, never from literals in TSX, so
// everything a visitor can run is covered. Writes .gate/status.json and
// .gate/report.md (the run/check split per page, and why each check-only
// snippet does not run), and fails when a snippet is below its declared
// status. `ran` says whether a fence prints something when run (with empty
// input if it has none), which is what gives it a Run button.
// A fence written ```cp unbuilt="stress decorators" shows a designed form the
// compiler does not build yet: it passes only while the compiler refuses it with
// an unbuilt code (cpl-diag's UNBUILT) and an unexpired tests/debt.toml row names
// `site: release 2: stress decorators`; once it runs, the attribute must go.
import { createHash } from 'node:crypto';
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { availableParallelism, tmpdir } from 'node:os';
import { Worker } from 'node:worker_threads';
import { browserBuild } from './browser-build.mjs';
import { cplBin } from './cpl-bin.mjs';
import { lspPool } from './cpl-lsp.mjs';

const web = dirname(dirname(fileURLToPath(import.meta.url)));
const repo = dirname(web);
const landingOnly = process.argv.includes('--landing');
const cpl = cplBin();
if (!existsSync(cpl)) execFileSync('cargo', ['build', '--release', '-q', '-p', 'cpl-cli'], { cwd: repo, stdio: 'inherit' });
// A cpl older than the compiler sources (or still being rebuilt) can report
// false failures; a failing run says so, without paying for a rebuild.
function newest(dir) {
  let t = 0;
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'target' || e.name.startsWith('.')) continue;
    const p = join(dir, e.name);
    t = Math.max(t, e.isDirectory() ? newest(p) : e.name.endsWith('.rs') ? statSync(p).mtimeMs : 0);
  }
  return t;
}
process.on('exit', (code) => {
  if (code && !process.env.CPL && newest(join(repo, 'crates')) > statSync(cpl).mtimeMs)
    console.error(`gate: WARNING: ${relative(repo, cpl)} is older than crates/; these failures may be stale (cargo build --release -p cpl-cli)`);
});

const rank = { fails: 0, checks: 1, runs: 2 };
const unbuiltCodes = [.../const UNBUILT: \[Code; \d+\] = \[([^\]]*)\]/.exec(readFileSync(join(repo, 'crates/cpl-diag/src/registry.rs'), 'utf8'))[1].matchAll(/"([EW]\d{4})"/g)].map((m) => m[1]);
const owed = new Set(
  [...readFileSync(join(repo, 'tests/debt.toml'), 'utf8').matchAll(/^items? = "(.*)"$/gm)].flatMap(([, v]) => v.split(';').map((i) => i.trim())),
);
const snippets = [];

function walk(dir, f) {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) walk(p, f);
    else f(p);
  }
}

walk(join(web, landingOnly ? 'content/landing' : 'content'), (p) => {
  if (p.endsWith('.cp')) {
    const base = p.replace(/(\.spec)?\.cp$/, '');
    const spec = p.endsWith('.spec.cp');
    const read = (ext) => (existsSync(`${base}.${ext}`) ? readFileSync(`${base}.${ext}`, 'utf8') : null);
    snippets.push({
      id: relative(web, p),
      source: readFileSync(p, 'utf8'),
      stdin: read('in') ?? '',
      expected: read('out'),
      declared: 'runs',
      spec,
    });
    const tests = join(dirname(p), 'tests.json');
    if (p.endsWith('/ref.cp') && existsSync(tests))
      JSON.parse(readFileSync(tests, 'utf8')).forEach((t, i) =>
        snippets.push({
          id: `${relative(web, p)}@test${i + 1}`,
          source: readFileSync(p, 'utf8'),
          stdin: t.input,
          expected: t.expected,
          declared: 'runs',
        }),
      );
  } else if (p.endsWith('.mdx')) {
    const text = readFileSync(p, 'utf8');
    const fence = /^```cp((?:[ \t][^\n]*)?)\n([\s\S]*?)^```/gm;
    let m;
    let i = 0;
    while ((m = fence.exec(text))) {
      i++;
      const meta = m[1];
      const rejects = /\brejects=([ER]\d{4})\b/.exec(meta)?.[1];
      const spec = /\bstatus=spec\b/.test(meta);
      const declared = rejects ? 'rejects' : (/\bstatus=(runs|checks)\b/.exec(meta)?.[1] ?? 'runs');
      const stdin = /\binput="([^"]*)"/.exec(meta)?.[1]?.replace(/\\n/g, '\n') ?? '';
      const unbuilt = /\bunbuilt="([^"]*)"/.exec(meta)?.[1];
      snippets.push({ id: `${relative(web, p)}#${i}`, source: m[2], stdin, expected: null, declared, rejects, spec, unbuilt });
    }
  }
});

// Reuse only results from the same checker and the exact program, input
// and expected output. Prebuild verifies the previous file before reuse.
const landingFile = join(web, 'generated/play-status.json');
const reused = {};
const fingerprints = new Map();
if (landingOnly) {
  if (!snippets.length) throw new Error('gate: no landing programs found');
  const prior = process.env.PLAY_REUSE ? JSON.parse(readFileSync(landingFile, 'utf8')) : {};
  for (const program of snippets) {
    const key = createHash('sha256').update(JSON.stringify([process.env.PLAY_CHECKER_KEY, program])).digest('hex');
    fingerprints.set(program.id, key);
    if (prior[program.id]?.key === key) reused[program.id] = prior[program.id];
  }
  const changed = snippets.filter((s) => !reused[s.id]);
  snippets.splice(0, snippets.length, ...changed);
}

const tmp = mkdtempSync(join(tmpdir(), 'cp-gate-'));
process.on('exit', () => rmSync(tmp, { recursive: true, force: true }));
// `sh` without blocking, so snippets run on every core.
const shAsync = (args, input = '', ms = 20000) =>
  new Promise((resolve) => {
    const p = spawn(cpl, args);
    let stdout = '';
    let stderr = '';
    p.stdout.setEncoding('utf8').on('data', (d) => (stdout += d));
    p.stderr.setEncoding('utf8').on('data', (d) => (stderr += d));
    const timer = setTimeout(() => p.kill(), ms);
    p.on('error', (e) => {
      clearTimeout(timer);
      resolve({ status: null, stdout, stderr: stderr + String(e) });
    });
    p.on('close', (status) => {
      clearTimeout(timer);
      resolve({ status, stdout, stderr });
    });
    p.stdin.on('error', () => {});
    p.stdin.end(input);
  });

// A `cpl/run` result as the CLI's `cpl check` and `cpl run` would answer.
const asCli = (r) => {
  if (r.kind === 'ran') {
    const said = r.trap ? `error[${r.trap.code}]: ${r.trap.message}\n` : r.limit ? `error: hit the ${JSON.stringify(r.limit)} limit\n` : '';
    return { check: { status: 0, stdout: '', stderr: '' }, run: { status: r.status === 'exit' ? (r.exitCode ?? 0) : 1, stdout: r.stdout, stderr: said + r.stderr } };
  }
  const errors = r.kind === 'diagnostics' ? r.diagnostics.filter((d) => d.severity === 1).map((d) => `error[${d.code}]: ${d.message.split('\n')[0]}`) : [`error: ${r.kind === 'timeout' ? 'no answer in 20 s' : r.message}`];
  const check = { status: 1, stdout: '', stderr: errors.join('\n') + '\n' };
  return { check, run: check };
};
// The three files in the library walkthrough form one project. Compile the
// published text together, including the relative path in its manifest.
async function checkLibrary() {
  const guide = readFileSync(join(web, 'content/docs/guides/stdlib.mdx'), 'utf8');
  const files = new Map();
  for (const [, name, body] of guide.matchAll(/^```(?:toml|text) title="([^"]+)"\n([\s\S]*?)^```/gm)) {
    files.set(name, body);
  }
  const dir = join(tmp, 'library');
  mkdirSync(join(dir, 'kit'), { recursive: true });
  for (const name of ['cp.toml', 'kit/points.cp', 'main.cp']) {
    if (!files.has(name)) throw new Error(`stdlib walkthrough lacks ${name}`);
    writeFileSync(join(dir, name), files.get(name));
  }
  for (const command of ['check', 'run']) {
    const result = await shAsync([command, join(dir, 'main.cp')]);
    if (result.status !== 0 || (command === 'run' && result.stdout.trim() !== '25'))
      throw new Error(`stdlib walkthrough: cpl ${command} failed: ${result.stderr || result.stdout}`);
  }
}
if (!landingOnly) await checkLibrary();
const pool = lspPool(landingOnly ? Math.min(2, availableParallelism(), snippets.length) : availableParallelism());
const ranFirst = new Map();
const checked = new Map();
const refused = (r) => r.check.status !== 0 && r.check.stderr.startsWith('error[');
async function checkRun(k, file) {
  const r = ranFirst.get(k);
  // cpl/run refuses what fails to build. Ask cpl check whether those programs type-check.
  if (!refused(r)) return r;
  const check = checked.get(k) ?? (await shAsync(['check', file]));
  return { check, run: check.status === 0 ? r.run : check };
}
// `cpl check` takes many files and loads std once per call, so the refused programs
// are checked a batch per core instead of a process each.
async function checkBatches(ks) {
  const dir = join(tmp, 'batch');
  mkdirSync(dir, { recursive: true });
  const file = (k) => join(dir, `f${k}.cp`);
  for (const k of ks) writeFileSync(file(k), snippets[k].source);
  const n = Math.min(availableParallelism(), ks.length);
  await Promise.all(
    Array.from({ length: n }, async (_, b) => {
      const batch = ks.filter((_, i) => i % n === b);
      const r = await shAsync(['check', '--json', ...batch.map(file)], '', 120000);
      let files = null;
      try {
        files = JSON.parse(r.stdout).files;
      } catch {
        console.error(`gate: \`cpl check --json\` on ${batch.length} files gave no report (${r.stderr.trim().split('\n')[0]}); checking them one by one`);
        return;
      }
      for (const [i, f] of files.entries()) {
        const errors = (f.diagnostics ?? []).filter((d) => d.severity === 'error').map((d) => `error[${d.code}]: ${d.message.split('\n')[0]}`);
        if (f.error) errors.push(`error: ${f.error}`);
        checked.set(batch[i], { status: f.ok ? 0 : 1, stdout: '', stderr: errors.length ? errors.join('\n') + '\n' : '' });
      }
    }),
  );
}
const results = {};
let failed = 0;
if (!landingOnly) {
  // A practice problem is a folder (starter.cp, ref.cp, tests.json with a sample),
  // a Learn page that judges it and an entry in the practice meta.json.
  const learn = join(web, 'content/learn/practice');
  const listed = JSON.parse(readFileSync(join(learn, 'meta.json'), 'utf8')).pages;
  for (const id of readdirSync(join(web, 'content/practice'))) {
    const file = (name) => join(web, 'content/practice', id, name);
    const page = join(learn, `${id}.mdx`);
    const lacks = ['starter.cp', 'ref.cp', 'tests.json'].filter((f) => !existsSync(file(f)));
    if (existsSync(file('tests.json')) && !JSON.parse(readFileSync(file('tests.json'), 'utf8')).some((t) => t.sample)) lacks.push('a test with "sample": true');
    if (!existsSync(page) || !readFileSync(page, 'utf8').includes(`<Judge id="${id}"`)) lacks.push(`content/learn/practice/${id}.mdx with <Judge id="${id}">`);
    if (!listed.includes(id)) lacks.push('an entry in content/learn/practice/meta.json');
    const hints = existsSync(page) ? /<Judge[^>]*>([\s\S]*?)<\/Judge>/.exec(readFileSync(page, 'utf8'))?.[1] ?? '' : '';
    // handbook/guidelines/site-checklist.md site/R19.
    if (!/\]\(\/[^)]+\)/.test(hints)) lacks.push('a hint that links to the docs or a chapter');
    if (lacks.length) {
      failed++;
      console.error(`gate: practice problem ${id} lacks ${lacks.join(', ')}`);
    }
  }
}
// Each worker gets its own folder, so parallel runs never share a main.cp.
const slots = snippets.map(() => null);
const cli = snippets.map(() => null);
// What keeps each program below its declared status (or from its rejection), settled
// against fences-failing.tsv once every program has run.
const short = new Map();
const errorsOf = snippets.map((s) =>
  s.spec ? [`gate: ${s.id} is marked spec; every site program runs (site/R1): fix the checker or std, or drop the program`] : [],
);
async function gate(k, dir) {
  const s = snippets[k];
  const errors = errorsOf[k];
  const file = join(dir, 'main.cp');
  writeFileSync(file, s.source);
  const first = (r) => (r.stderr || r.stdout).split('\n').find((l) => l.startsWith('error')) ?? '';
  const { check, run } = await checkRun(k, file);
  // A fence written ```cp rejects=E0602 shows a mistake: it must fail `cpl check` with that code.
  // rejects=R0202 shows a trap: it checks, and `cpl run` on its input stops with that code.
  if (s.rejects) {
    const trap = s.rejects.startsWith('R');
    const out = trap ? run : check;
    const got = /^error\[([ER]\d{4})\]/m.exec(out.stderr || out.stdout)?.[1];
    const ok = out.status !== 0 && got === s.rejects;
    slots[k] = { status: ok ? 'rejects' : 'fails', declared: 'rejects', ...(ok ? {} : { note: `wanted ${s.rejects}, got ${got ?? 'no error'}` }) };
    if (!ok) short.set(k, `gate: ${s.id} should be rejected with ${s.rejects}: ${slots[k].note}`);
    return;
  }
  if (check.status === 0) cli[k] = { stdout: run.stdout, status: run.status };
  const matches = s.expected == null || run.stdout.trimEnd() === s.expected.trimEnd();
  // A program shown with no input and no output (a starter) runs until it reads: on empty stdin, running out of input is not a failure.
  const ranOut = !s.stdin && s.expected == null && /^error\[R0501\]/m.test(run.stderr || run.stdout);
  let status = 'fails';
  let note = '';
  if (check.status !== 0) note = first(check);
  else if ((run.status === 0 || ranOut) && matches) status = 'runs';
  else {
    status = 'checks';
    note = run.status === 0 ? `output ${JSON.stringify(run.stdout)} != expected` : first(run);
  }
  const ran = run.status === 0 && Boolean(run.stdout.trim());
  slots[k] = { status, declared: s.declared, ...(status === 'runs' ? { ran } : { note }) };
  if (s.unbuilt) {
    const code = /^error\[([EW]\d{4})\]/m.exec(check.stderr || check.stdout)?.[1];
    if (status === 'runs') errors.push(`gate: ${s.id} runs now: drop its unbuilt="${s.unbuilt}" and the tests/debt.toml item for it`);
    else if (!unbuiltCodes.includes(code)) errors.push(`gate: ${s.id} is marked unbuilt="${s.unbuilt}" but fails with ${note || 'no unbuilt code'}`);
    else if (!owed.has(`site: release 2: ${s.unbuilt}`)) errors.push(`gate: ${s.id} is unbuilt="${s.unbuilt}" but no tests/debt.toml row names \`site: release 2: ${s.unbuilt}\``);
    else slots[k].owed = true;
    return;
  }
  if (rank[status] < rank[s.declared]) short.set(k, `gate: ${s.id} is ${status}, declared ${s.declared}: ${note}`);
}
const fencesFrom = Date.now();
let next = 0;
await Promise.all(
  Array.from({ length: Math.min(availableParallelism(), snippets.length) }, async () => {
    while (next < snippets.length) {
      const k = next++;
      ranFirst.set(k, asCli(await pool.run(snippets[k].source, snippets[k].stdin, 20000)));
    }
  }),
);
await checkBatches(snippets.map((s, k) => k).filter((k) => refused(ranFirst.get(k))));
next = 0;
await Promise.all(
  Array.from({ length: Math.min(availableParallelism(), snippets.length) }, async (_, w) => {
    const dir = join(tmp, `w${w}`);
    mkdirSync(dir, { recursive: true });
    while (next < snippets.length) await gate(next++, dir);
  }),
);
console.log(`gate: ${snippets.length} ${snippets.length === 1 ? 'program' : 'programs'} checked and run in ${((Date.now() - fencesFrom) / 1000).toFixed(1)}s`);
if (landingOnly) {
  pool.close();
  const errors = [...errorsOf.flat(), ...short.values()];
  for (const error of errors) console.error(error);
  if (errors.length) process.exit(1);
  mkdirSync(join(web, 'generated'), { recursive: true });
  const statuses = { ...reused };
  snippets.forEach((s, k) => { statuses[s.id] = { ...slots[k], key: fingerprints.get(s.id), source: s.source, stdin: s.stdin }; });
  writeFileSync(landingFile, JSON.stringify(statuses, null, 2) + '\n');
  process.exit(0);
}
// A program below its declared status because the compiler is wrong (the page is right
// per spec) is listed in fences-failing.tsv with what cpl said, while an unexpired
// tests/debt.toml row names the file. The gate fails on a short program the list lacks
// and on a row whose program now meets its status; GATE_WRITE=1 rewrites the list.
const failingList = join(web, 'fences-failing.tsv');
const listedShort = new Set(
  (existsSync(failingList) ? readFileSync(failingList, 'utf8').split('\n') : []).filter((l) => l.trim() && !l.startsWith('#')).map((l) => l.split('\t')[0]),
);
const shortIds = new Set([...short.keys()].map((k) => snippets[k].id));
for (const [k, e] of short) {
  if (listedShort.has(snippets[k].id) || process.env.GATE_WRITE) slots[k].owed = true;
  else errorsOf[k].push(e);
}
if (process.env.GATE_WRITE) {
  const rows = [...short].map(([k]) => [snippets[k].id, (slots[k].note ?? '').replace(/\s+/g, ' ').slice(0, 200)]).sort((a, b) => a[0].localeCompare(b[0]));
  writeFileSync(failingList, ['# id\twhat cpl said', ...rows.map((r) => r.join('\t'))].join('\n') + '\n');
  console.log(`gate: wrote ${rows.length} rows to web/fences-failing.tsv`);
} else {
  for (const id of listedShort) {
    if (shortIds.has(id)) continue;
    failed++;
    console.error(`gate: ${id} is listed in web/fences-failing.tsv but ${snippets.some((s) => s.id === id) ? 'meets its declared status' : 'is no program'}; delete its row (GATE_WRITE=1)`);
  }
}
if (listedShort.size && !owed.has('site: web/fences-failing.tsv')) {
  failed++;
  console.error('gate: web/fences-failing.tsv lists programs but no unexpired tests/debt.toml row names `site: web/fences-failing.tsv`');
}
// The browser must mean what the CLI means (site/R1): every program that runs
// gets the same stdout and the same success from cpl.wasm's `cpl/run`.
const wasmDir = browserBuild();
if (!wasmDir) console.log('gate: no browser build (scripts/build-wasm.sh); skipping the browser differential');
else {
  const started = Date.now();
  const todo = snippets.map((s, k) => k).filter((k) => cli[k] && slots[k]?.status === 'runs');
  const spawnWorker = () => new Worker(join(web, 'scripts/wasm-worker.mjs'), { workerData: { dir: wasmDir } });
  // A worker that gives no answer in 20 s is replaced, and the program counts
  // as too slow for the browser.
  const ask = (w, msg) =>
    new Promise((resolve) => {
      const done = (r) => {
        clearTimeout(timer);
        w.off('message', done);
        w.off('error', failed);
        resolve(r);
      };
      const failed = (e) => done({ error: String(e) });
      const timer = setTimeout(() => done({ error: 'timeout: no answer in 20 s' }), 20000);
      w.on('message', done);
      w.on('error', failed);
      w.postMessage(msg);
    });
  let at = 0;
  const slow = [];
  await Promise.all(
    Array.from({ length: Math.min(availableParallelism(), todo.length) }, async () => {
      let w = spawnWorker();
      while (at < todo.length) {
        const k = todo[at++];
        const s = snippets[k];
        const c = cli[k];
        const r = await ask(w, { source: s.source, stdin: s.stdin });
        // Too slow for the browser's limits is a performance gap, counted and
        // listed below; a different answer is a failure.
        if (r.error?.startsWith('timeout') || r.limit) {
          slow.push(s.id);
          if (r.error) (await w.terminate(), (w = spawnWorker()));
          continue;
        }
        let differs = null;
        if (r.error) {
          differs = r.error;
          await w.terminate();
          w = spawnWorker();
        } else if (r.stdout !== c.stdout || r.ok !== (c.status === 0))
          differs = `its ${r.ok === (c.status === 0) ? 'output' : 'success'} (${JSON.stringify(r.stdout?.slice(0, 80))} vs ${JSON.stringify(c.stdout.slice(0, 80))})`;
        if (differs) errorsOf[k].push(`gate: ${s.id} differs in the browser from cpl: ${differs}`);
      }
      await w.terminate();
    }),
  );
  console.log(`gate: browser differential: ${todo.length} programs in ${((Date.now() - started) / 1000).toFixed(1)}s; ${slow.length} too slow for the browser's limits`);
  for (const id of slow) console.log(`gate:   too slow in the browser: ${id}`);
  mkdirSync(join(web, '.gate'), { recursive: true });
  writeFileSync(join(web, '.gate/browser-slow.json'), JSON.stringify(slow, null, 2) + '\n');
}
snippets.forEach((s, k) => {
  results[s.id] = slots[k];
  for (const e of errorsOf[k]) {
    failed++;
    console.error(e);
  }
});

mkdirSync(join(web, '.gate'), { recursive: true });
writeFileSync(join(web, '.gate/status.json'), JSON.stringify(results, null, 2) + '\n');
const pages = {};
for (const [id, r] of Object.entries(results)) {
  if (id.includes('@test')) continue;
  const page = id.replace(/#\d+$/, '').replace(/\/[^/]+\.cp$/, '/');
  const p = (pages[page] ??= { runs: 0, checks: 0, fails: 0, rejects: 0, notes: [] });
  p[r.status]++;
  if (r.status !== 'runs' && r.status !== 'rejects') p.notes.push(`  - \`${id}\` ${r.status}: ${r.note}`);
}
writeFileSync(
  join(web, '.gate/report.md'),
  ['# Snippet status by page', '', '| page | snippets | runs | check-only | fails |', '|---|---|---|---|---|']
    .concat(Object.entries(pages).map(([k, p]) => `| ${k} | ${p.runs + p.checks + p.fails + p.rejects} | ${p.runs + p.rejects} | ${p.checks} | ${p.fails} |`))
    .concat(['', '## Does not run', ''], Object.values(pages).flatMap((p) => p.notes))
    .join('\n') + '\n',
);
const corpus = {};
const corpusFrom = Date.now();
const specs = execFileSync('uv', ['run', '--quiet', 'python', 'scripts/corpus.py', 'ls', '--file', 'spec.cp'], { cwd: repo, encoding: 'utf8' });
// A spec reads its input, so it runs a few steps: building at all is what `checks` means.
await Promise.all(
  specs.split('\n').filter(Boolean).map(async (spec) => {
    const r = await pool.run(readFileSync(join(repo, spec), 'utf8'), '', 20000, { steps: 1000 });
    corpus[spec.split('/').at(-2)] = r.kind === 'ran' ? 'checks' : 'spec';
  }),
);
pool.close();
console.log(`gate: corpus: ${Object.keys(corpus).length} specs in ${((Date.now() - corpusFrom) / 1000).toFixed(1)}s`);
writeFileSync(join(web, '.gate/corpus.json'), JSON.stringify(corpus, null, 2) + '\n');
const counts = Object.values(results).reduce((c, r) => ((c[r.status] = (c[r.status] ?? 0) + 1), c), {});
console.log(`gate: ${snippets.length} snippets`, counts, failed ? `${failed} below declared` : 'ok');
process.exit(failed ? 1 : 0);
