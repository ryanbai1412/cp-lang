import { execFileSync } from 'node:child_process';
import { basename, dirname } from 'node:path';

/** The corpus walker owns which problem packages have a spec. */
export function corpusSpecs(repo: string) {
  const files = execFileSync('uv', ['run', '--quiet', 'python', 'scripts/corpus.py', 'ls', '--file', 'spec.cp'], {
    cwd: repo,
    encoding: 'utf8',
  });
  return files.split(/\r?\n/).filter(Boolean).map((file) => ({ file, problem: basename(dirname(file)) }));
}
