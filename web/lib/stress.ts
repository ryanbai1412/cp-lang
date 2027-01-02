import { firstDifference } from './cases';
import { ran, run, stressStep, type StressPlan, type StressResult } from './cpl';

export type Draw = {
  input: string;
  cursor?: number;
  expected?: string;
  actual?: string;
  trap?: string;
  site?: string;
  original?: Draw;
};

export type Stats = {
  checked: number;
  distinct: number;
  capped: boolean;
  elapsed: number;
  failures: Draw[];
  status: 'running' | 'complete' | 'time';
  rechecked: boolean;
};

type Target = { source: string; target: string };
type Search = Target & {
  seed: number;
  count?: number;
  seconds?: number;
  ranges?: StressPlan['ranges'];
  replay?: string;
};
type Comparison = Draw & { expected: string; actual: string };

class ProgramError extends Error {}

function output(result: StressResult, label: 'Generator' | 'Brute' | 'Solution') {
  if (result.kind === 'diagnostics') {
    throw new ProgramError(result.diagnostics.map(d =>
      `${label} line ${d.range.start.line + 1} · ${d.code}\n${d.message}`).join('\n'));
  }
  if (result.kind !== 'ran') throw Error('Reload to use the latest compiler.');
  const value = ran(result);
  if (!value.ok && !(label === 'Solution' && result.status === 'trap' && result.trap)) {
    throw new ProgramError(`${label}\n${value.stderr || result.status}`);
  }
  return result;
}

export async function inspect(source: string, signal: AbortSignal) {
  const result = await stressStep(source, { action: 'plan' }, signal);
  if (result.kind !== 'plan') throw Error('Reload to use the latest compiler.');
  return result;
}

async function generate(source: string, seed: number, index: number, signal: AbortSignal) {
  const result = await stressStep(source, { action: 'generate', seed, index }, signal);
  signal.throwIfAborted();
  return result.kind === 'generated' ? result.input : output(result, 'Generator').stdout;
}

export async function preview(source: string, seed: number, cursor: number, signal: AbortSignal) {
  return { input: await generate(source, seed, cursor, signal), cursor: cursor + 1 };
}

export async function runBrute({ source, target }: Target, input: string, signal: AbortSignal) {
  const brute = await stressStep(source, { action: 'brute', name: target }, signal, input);
  signal.throwIfAborted();
  return { input, expected: output(brute, 'Brute').stdout };
}

export async function compare(job: Target, input: string, signal: AbortSignal): Promise<Comparison> {
  const { source } = job;
  const { expected } = await runBrute(job, input, signal);
  const solution = await run(source, input, { outputBytes: 65536 }, signal);
  signal.throwIfAborted();
  const { stdout: actual, trap } = output(solution, 'Solution');
  if (!trap) return { input, expected, actual };
  const site = trap.location && JSON.stringify([trap.code, trap.location]);
  const line = trap.location ? ' at line ' + (trap.location.range.start.line + 1) : '';
  return { input, expected, actual, trap: `error[${trap.code}]${line}: ${trap.message}`, site };
}

function failed(draw: Comparison) {
  return !!draw.trap || firstDifference(draw.expected, draw.actual) !== null;
}

// Only change individual values when the compiler proves independent bounds.
// For dependent shapes every candidate must come from the user's generator.
async function reduce(job: Search, original: Comparison, signal: AbortSignal, deadline: number, update: (draw: Draw) => void) {
  if (original.trap && !original.site) return;
  let best = original;
  const ranges = job.ranges ?? [];
  const values = ranges.length ? original.input.trim().split(/\s+/).map(BigInt) : [];
  for (let probe = 0; probe < 64 && performance.now() < deadline; probe++) {
    signal.throwIfAborted();
    let input: string;
    const index = Math.floor(probe / 2);
    let candidate: bigint | undefined;
    if (ranges.length) {
      if (index >= ranges.length) break;
      const { lo, hi } = ranges[index];
      const target = BigInt(lo) > 0 ? BigInt(lo) : BigInt(hi) < 0 ? BigInt(hi) : 0n;
      candidate = probe % 2 ? (values[index] + target) / 2n : target;
      if (candidate === values[index]) continue;
      input = values.with(index, candidate).join('\n') + '\n';
    } else {
      input = await generate(job.source, job.seed, probe, signal);
      if (input.length >= best.input.length) continue;
    }
    try {
      const draw = await compare(job, input, signal);
      const reproduces = original.trap ? draw.site === original.site : !draw.trap && failed(draw);
      if (!reproduces) continue;
      best = { ...draw, original };
      if (candidate !== undefined) values[index] = candidate;
      update(best);
    } catch (error) {
      if (!(error instanceof ProgramError)) throw error;
    }
  }
}

export async function search(job: Search, signal: AbortSignal, receive: (data: Stats) => void) {
  const { source, seed, count, seconds } = job;
  const start = performance.now();
  const deadline = seconds ? start + seconds * 1000 : Infinity;
  let lastUpdate = start;
  let checked = 0;
  let rechecked = false;
  const seen = new Set<string>();
  let remaining = 2 ** 20;
  let capped = false;
  const failures: Draw[] = [];
  const publish = (status: Stats['status']) => {
    lastUpdate = performance.now();
    receive({ checked, distinct: seen.size, capped, failures: [...failures], rechecked,
      elapsed: lastUpdate - start, status });
  };

  if (job.replay !== undefined) {
    const replay = await compare(job, job.replay, signal);
    if (failed(replay)) {
      failures.push(replay);
      publish('complete');
      return;
    }
    rechecked = true;
  }

  let extraUntil = Infinity;
  let limit = count || Infinity;
  while (checked < limit && performance.now() < Math.min(deadline, extraUntil)) {
    signal.throwIfAborted();
    const input = await generate(source, seed, checked, signal);
    const draw = await compare(job, input, signal);
    checked++;
    if (!seen.has(input)) {
      if (seen.size >= 65536 || remaining < input.length) capped = true;
      else {
        seen.add(input);
        remaining -= input.length;
      }
    }
    if (failed(draw) && !failures.some(f => f.input === input || f.original?.input === input)) {
      failures.push(draw);
      publish('running');
      if (failures.length === 1) {
        await reduce(job, draw, signal, Math.min(deadline, performance.now() + 1000), smaller => {
          failures[0] = smaller;
          publish('running');
        });
        extraUntil = performance.now() + 250;
        limit = Math.min(limit, checked + 64);
      }
      if (failures.length === 6) break;
    }
    if (performance.now() - lastUpdate >= 150) publish('running');
  }
  publish(performance.now() >= deadline ? 'time' : 'complete');
}
