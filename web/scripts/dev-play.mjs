import { execFile, spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, watch } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { promisify } from 'node:util';
import { repo, web } from './prebuild/cache.mjs';
import { playInputs } from './prebuild/stages.mjs';
import { files } from './browser-build.mjs';
import { playServer, snapshot } from './play-server.mjs';

// Allow a cold worker or Next compile to share CPU with local Rust builds.
const probeTimeout = 60_000;
const port = process.env.PORT || '3000';
const origin = `http://127.0.0.1:${port}`;
const next = join(web, 'node_modules/.bin/next');
if (!existsSync(next)) throw new Error('Missing Next. Run pnpm install from the repository root.');
const target = 'wasm32-unknown-unknown';
const { stdout } = await promisify(execFile)('rustc', ['--print', 'target-libdir', '--target', target], { cwd: repo });
if (!existsSync(stdout.trim())) throw new Error(`Missing Rust target. Run rustup target add ${target}.`);
mkdirSync(join(web, 'generated'), { recursive: true });
const root = mkdtempSync(join(web, 'generated/.cache-play-'));
const state = { current: { examples: [], progress: 'Building compiler…' } };
const assets = playServer(root, state);
assets.listen(0, '127.0.0.1');
await once(assets, 'listening');
const env = { ...process.env, CPL_PLAY_PREVIEW: '1', CPL_PLAY_ORIGIN: `http://127.0.0.1:${assets.address().port}` };
let server;
let build;
let changed;
let dirty;
let timer;

function schedule(file) {
  clearTimeout(timer);
  timer = setTimeout(() => {
    dirty = true;
    changed.resolve(relative(repo, file));
  }, 300);
}

// Watch a file's parent so editors that replace it atomically keep working.
for (const input of playInputs) {
  const path = join(repo, input);
  const recursive = statSync(path).isDirectory();
  const dir = recursive ? path : dirname(path);
  watch(dir, { recursive }, (_, name) => {
    const file = name ? join(dir, name) : path;
    if (recursive || file === path) schedule(file);
  });
}

function stop(code) {
  server?.kill();
  build?.kill();
  rmSync(root, { recursive: true, force: true });
  process.exit(code);
}
for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => stop(0));

function startNext(retrying = false) {
  server = spawn(next, ['dev', '--hostname', '0.0.0.0', '--port', port], { cwd: web, stdio: 'inherit', env });
  const start = Date.now();
  server.once('exit', (code, signal) => {
    console.error(`dev:play: Next exited (${signal ?? code})`);
    if ((retrying || !state.current.build) && Date.now() - start < 30000) stop(1);
    console.error('dev:play: restarting Next with the last verified compiler');
    startNext(true);
  });
}

async function prebuild() {
  build = spawn(process.execPath, ['scripts/prebuild.mjs', '--play'], { cwd: web, stdio: ['ignore', 'pipe', 'pipe'] });
  let errors = '';
  build.stderr.on('data', (chunk) => {
    process.stderr.write(chunk);
    errors = (errors + chunk).slice(-4000);
  });
  build.stdout.on('data', (chunk) => {
    process.stdout.write(chunk);
    if (String(chunk).includes('wasm: rebuilding')) state.current.progress = 'Building browser compiler…';
    if (String(chunk).includes('building cpl-cli')) state.current.progress = 'Building native compiler…';
  });
  const [code, signal] = await once(build, 'close');
  build = null;
  if (code !== 0) throw new Error(errors.trim() || `prebuild exited (${signal ?? code})`);
}

async function verify(candidate) {
  // Wait for Next to bind, then request the real route. A compile error
  // or a missing dependency must never produce a ready link.
  state.candidate = candidate;
  let response;
  for (let attempt = 0; attempt < probeTimeout / 150; attempt++) {
    try {
      response = await fetch(origin + '/play/', { headers: { 'x-play-probe': '1' }, signal: AbortSignal.timeout(probeTimeout) });
      break;
    } catch (error) {
      if (error.cause?.code !== 'ECONNREFUSED') throw error;
      await delay(150);
    }
  }
  const html = await response?.text();
  if (!response?.ok || !html.includes('Load an example') || !html.includes(`data-examples="${candidate.examples.length}"`) || !candidate.examples.length)
    throw new Error(`/play/ failed to render the picker (HTTP ${response?.status ?? 'unavailable'})`);
  if (candidate.build === state.current.build) return;
  const dir = join(root, candidate.build);
  for (const file of files) {
    const result = await fetch(`${origin}/wasm/${candidate.build}/${file}`, { signal: AbortSignal.timeout(probeTimeout) });
    if (!result.ok || !readFileSync(join(dir, file)).equals(Buffer.from(await result.arrayBuffer())))
      throw new Error(`Served ${file} differs from the compiler build (HTTP ${result.status})`);
  }
  state.current.progress = 'Checking Format and Run…';
  const { stdout } = await promisify(execFile)(process.execPath, ['scripts/play-smoke.mjs', dir], { cwd: web, timeout: probeTimeout });
  process.stdout.write(stdout);
}

startNext();
for (;;) {
  dirty = false;
  changed = Promise.withResolvers();
  state.current.progress = 'Building compiler…';
  state.current.error = '';
  state.current.details = '';
  try {
    await prebuild();
    if (dirty) continue;
    const candidate = snapshot(root);
    await verify(candidate);
    if (dirty) continue;
    state.current = candidate;
    console.log(`dev:play: verified ${candidate.examples.length} examples, open http://localhost:${port}/play/`);
  } catch (error) {
    if (dirty) continue;
    state.current.progress = '';
    const details = error.stderr || error.message;
    const location = details.match(/\/(cpl(?:\.worker)?\.js:\d+(?::\d+)?)/)?.[1];
    const diagnostic = details.match(/^(?:\w*Error:|error(?:\[\w+\])?:|gate:).*$/m)?.[0] ?? details.split('\n')[0];
    state.current.error = location ? `${location} — ${diagnostic}` : diagnostic;
    state.current.details = details;
    console.error(error.message, '\ndev:play: fix the error and save to retry');
  }
  console.log(`dev:play: ${await changed.promise} changed, refreshing playground`);
}
