import { firstDifference, type Difference } from './cases';
import { ran, run, type RunRole } from './cpl';

export type Generator = { helper: string; body: string };
export type Programs = { solution: string; brute: string; generator: Generator };
export type Comparison = {
  input: string;
  expected: string;
  actual: string;
  difference: Difference | null;
  trap?: { site?: string; code: string; line?: number; message: string };
};

class ProgramError extends Error {}

async function execute(source: string, input: string, signal: AbortSignal, role?: RunRole, offset = 0) {
  const label = role === 'generator' ? 'Generator' : role === 'brute' ? 'Brute' : 'Solution';
  const result = await run(source, input, { outputBytes: 65536 }, signal, role);
  signal.throwIfAborted();
  if (result.kind === 'diagnostics') {
    const errors = result.diagnostics.map(d => {
      const line = d.range.start.line + 1 - offset;
      return `${label} ${line > 0 ? 'line ' + line : 'draw helper'} · ${d.code}\n${d.message}`;
    });
    throw new ProgramError(errors.join('\n'));
  }
  const output = ran(result);
  if (!output.ok && !(role === undefined && result.status === 'trap' && result.trap)) {
    throw new ProgramError(`${label}\n${output.stderr || result.status}`);
  }
  return result;
}

// The draw tape travels on stdin, so every candidate reuses the build.
// Rerunning the generator recomputes dependent bounds and array lengths.
export async function generate({ helper, body }: Generator, seed: number, signal: AbortSignal, cuts: number[] = []) {
  const stdin = `${seed} ${cuts.length}\n${cuts.join(' ')}\n`;
  return (await execute(helper + '\n' + body, stdin, signal, 'generator', helper.split('\n').length)).stdout;
}

export async function compare(programs: Programs, input: string, signal: AbortSignal): Promise<Comparison> {
  const { stdout: expected } = await execute(programs.brute, input, signal, 'brute');
  const { stdout: actual, trap } = await execute(programs.solution, input, signal);
  if (trap) {
    const site = trap.location && JSON.stringify([trap.code, trap.location.uri, trap.location.range]);
    const line = trap.location && trap.location.range.start.line + 1;
    return { input, expected, actual, difference: null, trap: { site, code: trap.code, line, message: trap.message } };
  }
  return { input, expected, actual, difference: firstDifference(expected, actual) };
}

// Prefer fewer tokens, then shorter input, then smaller integers at equal
// length. String ordering on a fixed-width magnitude avoids losing Int bits.
function smaller(candidate: string, current: string) {
  const a = candidate.match(/\S+/g) ?? [];
  const b = current.match(/\S+/g) ?? [];
  if (a.length !== b.length) return a.length < b.length;
  if (candidate.length !== current.length) return candidate.length < current.length;
  for (let i = 0; i < a.length; i++) {
    if (a[i] === b[i]) continue;
    if (!/^-?\d+$/.test(a[i]) || !/^-?\d+$/.test(b[i])) return false;
    const x = a[i].replace(/^-/, '');
    const y = b[i].replace(/^-/, '');
    return x.length === y.length ? x < y : x.length < y.length;
  }
  return false;
}

// Start with a whole block, then try individual draws. Stop always leaves
// the last confirmed failure replayable, including during the first probe.
export async function shrink(programs: Programs, seed: number, original: Comparison,
  signal: AbortSignal, improved: (result: Comparison) => void) {
  if (original.trap && !original.trap.site) return;
  let best = original;
  let cuts = Array<number>(32).fill(0);
  const deadline = performance.now() + 4000;
  for (let index = -1; index < cuts.length; index++) {
    for (const mode of [1, 2]) {
      if (performance.now() >= deadline) return;
      const next = cuts.slice();
      if (index < 0) next.fill(mode);
      else next[index] = mode;
      try {
        const input = await generate(programs.generator, seed, signal, next);
        if (!smaller(input, best.input)) continue;
        const result = await compare(programs, input, signal);
        const reproduces = original.trap
          ? result.trap?.site === original.trap.site
          : result.difference !== null;
        if (!reproduces) continue;
        best = result;
        cuts = next;
        improved(best);
        break;
      } catch (error) {
        // A smaller draw may violate a generator assertion or a brute precondition.
        if (!(error instanceof ProgramError)) throw error;
      }
    }
  }
}
