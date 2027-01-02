import { draftHash } from './draft';
import { parseCases } from './cases';
import { solution } from './workspace';
import type { Generator } from './stress';

export type Seed = { src: string; in: string; cases?: import('./cases').Sample[] };

export function importDraft(seed: Seed, name: string, generator?: Generator) {
  const cases = seed.cases ?? [{ input: seed.in }];
  const file = solution(name, '', { source: seed.src, cases, brute: '' });
  const shared = !!location.hash || location.pathname.startsWith('/p/');
  file.origin = shared ? location.pathname + ':' + draftHash(location.hash) : 'example:' + name;
  const read = (scope: string, start: string) => {
    try { return localStorage.getItem('cp-draft:' + location.pathname + ':' + scope + ':' + draftHash(start)); }
    catch { return null; }
  };
  const data = JSON.stringify(cases);
  file.source = read('src:' + data, seed.src) ?? (!shared ? read('src:', seed.src) : null) ?? seed.src;
  const tests = read('cases:' + seed.src, data);
  const input = !shared && read('in:' + seed.src, cases[0].input);
  if (tests) {
    try { file.cases = parseCases(JSON.parse(tests)) ?? cases; } catch { /* Keep the starter. */ }
  } else if (typeof input === 'string') file.cases = [{ input }];
  file.brute = read('brute:' + seed.src, '') ?? '';
  if (generator) file.generator = read('generator:' + seed.src, generator.body) ?? undefined;
  return file;
}
