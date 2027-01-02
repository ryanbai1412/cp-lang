// Next hot-reloads application code. Only inputs to the generated artifacts
// need a fresh prebuild and server (Next caches the gate at module load).
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { statSync, watch } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { repo, web } from './prebuild/cache.mjs';
import { playInputs } from './prebuild/stages.mjs';

const port = process.env.PORT || '3000';
const url = `http://localhost:${port}/play/`;
let child;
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

function start(command, args) {
  child = spawn(command, args, {
    cwd: web,
    stdio: 'inherit',
    env: { ...process.env, CPL_PLAY_PREVIEW: '1' },
  });
  return once(child, 'exit').then(([code]) => code ?? 1);
}

for (const signal of ['SIGINT', 'SIGTERM']) {
  process.once(signal, () => {
    child?.kill(signal);
    process.exit();
  });
}

let served = false;
for (;;) {
  // Never interrupt a prebuild midway through writing its outputs. Coalesce
  // edits during the build and check the latest inputs before serving.
  dirty = false;
  changed = Promise.withResolvers();
  const code = await start(process.execPath, ['scripts/prebuild.mjs', '--play']);
  if (dirty) continue;
  if (code) {
    if (!served) process.exit(code);
    console.error('dev:play: fix the error and save to retry');
    await changed.promise;
    continue;
  }

  const exited = start('next', ['dev', '--hostname', '0.0.0.0', '--port', port]);
  console.log(`dev:play: open ${url}`);
  served = true;
  const result = await Promise.race([exited, changed.promise]);
  if (typeof result === 'number') process.exit(result);
  console.log(`dev:play: ${result} changed, refreshing playground`);
  child.kill();
  await exited;
}
