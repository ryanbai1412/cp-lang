import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Status } from '@/components/status-badge';
import { corpusSpecs } from './corpus-specs';

const repo = join(process.cwd(), '..');

interface Submission {
  id: string;
  language: string;
  result: string;
  time: number;
  memory_kb: number;
  file: string;
}

interface Meta {
  problem: string;
  source: string;
  submissions: Submission[];
  artifacts: { dream?: string[]; port?: string[]; spec?: string[] };
  tags?: string[];
  difficulty?: string;
  spec?: string;
  dream?: string;
  notes?: string;
}

export interface Entry {
  problem: string;
  source: string;
  tags: string[];
  difficulty: string;
  review: string;
  notes: string;
  statement: string;
  spec: string;
  status?: Status;
  cpp: string;
  cppFile: string;
  cppTime: number;
}

const read = (p: string) => readFileSync(join(repo, p), 'utf8');
const lines = (s: string) => s.replace(/\n+$/, '').split('\n').length;

let cache: Entry[] | null = null;

export function corpus(): Entry[] {
  if (cache) return cache;
  const dir = join(repo, 'corpus/problems');
  // Playground builds only check landing examples. Even a previous full
  // build's verdicts may describe a different compiler.
  const preview = process.env.NODE_ENV === 'development' && process.env.CPL_PLAY_PREVIEW === '1';
  const status: Record<string, Status | undefined> = preview
    ? Object.fromEntries(corpusSpecs(repo).map(({ problem }) => [problem, undefined]))
    : JSON.parse(readFileSync(join(process.cwd(), '.gate/corpus.json'), 'utf8'));
  const ids = Object.keys(status);
  cache = ids
    .filter((p) => existsSync(join(dir, p, 'meta.json')))
    .map((p) => JSON.parse(readFileSync(join(dir, p, 'meta.json'), 'utf8')) as Meta)
    .filter((m) => m.spec && m.spec !== 'none' && m.artifacts.spec?.length)
    .flatMap((m) => {
      const ac = m.submissions.find((s) => s.language.startsWith('CPP') && s.result === 'AC');
      const spec = m.artifacts.spec![0];
      if (!ac || !existsSync(join(repo, ac.file)) || !existsSync(join(repo, spec))) return [];
      return [
        {
          problem: m.problem,
          source: m.source,
          tags: m.tags ?? [],
          difficulty: m.difficulty ?? 'unrated',
          review: m.spec!,
          notes: m.notes ?? '',
          statement: `https://dmoj.ca/problem/${m.problem}`,
          spec: read(spec),
          status: status[m.problem],
          cpp: read(ac.file),
          cppFile: ac.file,
          cppTime: ac.time,
        },
      ];
    })
    .sort((a, b) => a.problem.localeCompare(b.problem));
  return cache;
}

export const lineCount = lines;
