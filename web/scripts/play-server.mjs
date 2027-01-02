import { playLibrary } from './play-library.mjs';
// Next proxies /wasm/* here in preview only. Retain immutable generations
// for the session: even an old tab can lazily start its first run worker.
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { createReadStream, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pipeline } from 'node:stream';
import { dist, files } from './browser-build.mjs';
import { web } from './prebuild/cache.mjs';
import { hero, lib, play } from '../lib/play-examples.ts';

export function snapshot(root) {
  const gate = JSON.parse(readFileSync(join(web, 'generated/play-status.json')));
  const examples = [];
  for (const [group, items] of Object.entries({ hero, play, lib })) {
    for (const { id, title } of items) {
      const entry = gate[`content/landing/${group}/${id}.cp`];
      if (entry?.status !== 'runs') throw new Error(`Missing runnable example: ${group}/${id}`);
      examples.push({ id, title, source: entry.source, stdin: entry.stdin });
    }
  }
  const [helper, body] = readFileSync(join(web, 'content/stress/generator.cp'), 'utf8').split('\n// Generator body\n');
  if (!helper || !body) throw new Error('Missing stress generator helper or example');
  const { version } = JSON.parse(readFileSync(join(web, 'content/generated/cli.json')));
  const bytes = files.map((file) => readFileSync(join(dist, file)));
  const hash = createHash('sha256');
  for (const data of bytes) hash.update(String(data.length) + ':').update(data);
  const build = hash.digest('hex');
  const dir = join(root, build);
  if (mkdirSync(dir, { recursive: true }))
    files.forEach((file, i) => writeFileSync(join(dir, file), bytes[i]));
  return { build, examples, generator: { helper, body }, version };
}

export function playServer(root, state) {
  return createServer((req, res) => {
    const path = req.url.split('?')[0];
    if (path.startsWith('/api/library/')) return playLibrary(req, res);
    res.setHeader('Cache-Control', 'no-store');
    if (path === '/wasm/status.json' || path === '/probe') {
      res.setHeader('Content-Type', 'application/json');
      return res.end(JSON.stringify(path === '/probe' ? state.candidate ?? state.current : state.current));
    }
    const match = /^\/wasm\/(?:([a-f0-9]{64})\/)?([^/]+)$/.exec(path);
    const build = match?.[1] ?? state.current.build;
    const file = match?.[2];
    if (!build || !files.includes(file)) return res.writeHead(404).end();
    res.setHeader('Content-Type', file.endsWith('.wasm') ? 'application/wasm' : 'text/javascript');
    const stream = createReadStream(join(root, build, file));
    stream.on('error', () => {
      if (!res.headersSent) res.writeHead(404).end();
    });
    stream.on('open', () => pipeline(stream, res, () => {}));
  });
}
