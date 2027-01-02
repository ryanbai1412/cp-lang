import type { CaseSpan } from '../../crates/cpl-wasm/js/cpl';

export type Iteration = { input: string; output: string; complete: boolean; inputStart: number; outputStart: number };
export type Multitest = { iterations: Iteration[]; prefix?: string };

// Decode each disjoint byte range once. A boundary inside a UTF-8 sequence
// must never turn into a different input when extracted.
export function matchCases(input: string, output: string, spans?: CaseSpan[], counted?: boolean): Multitest | undefined {
  if (!spans?.length || counted === undefined) return;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
  const stdin = encoder.encode(input);
  const stdout = encoder.encode(output);
  const iterations: Iteration[] = [];
  let read = 0, written = 0, inputStart = 0, outputStart = 0;
  try {
    for (const { input: [a, b], output: [c, d], complete } of spans) {
      if (![a, b, c, d].every(Number.isInteger) || a < read || b < a || b > stdin.length ||
          c < written || d < c || d > stdout.length) return;
      outputStart += decoder.decode(stdout.subarray(written, c)).length;
      inputStart += decoder.decode(stdin.subarray(read, a)).length;
      const consumed = decoder.decode(stdin.subarray(a, b));
      const text = decoder.decode(stdout.subarray(c, d));
      iterations.push({ input: consumed, inputStart, output: text, complete, outputStart });
      inputStart += consumed.length;
      outputStart += text.length;
      read = b;
      written = d;
    }
    const setup = decoder.decode(stdin.subarray(0, spans[0].input[0]));
    if (!counted) return { iterations, prefix: setup };
    // The last token consumed before the first call is the compiler's count.
    const count = /(?:^|[ \t\n\v\f\r])(\+?\d+)([ \t\n\v\f\r]*)$/.exec(setup);
    return { iterations, prefix: count
      ? setup.slice(0, setup.length - count[1].length - count[2].length) + '1' + count[2] : undefined };
  } catch {
    return;
  }
}

type Band = { start: number; end: number; test?: number; debug?: boolean };

// Token reads often consume the newline *before* a test. For painting only,
// give that separator to the preceding line. Never change extraction bytes.
export function inputBands(value: string, batch: Multitest) {
  let pos = 0;
  return batch.iterations.map(({ inputStart, input }, test) => {
    let start = Math.max(pos, inputStart);
    let end = inputStart + input.length;
    if (start && value[start - 1] !== '\n') {
      const separator = /^[ \t\r]*\n/.exec(value.slice(start, end));
      if (separator) start += separator[0].length;
    }
    if (end > start && value[end - 1] !== '\n') {
      const separator = /^[ \t\r]*\n/.exec(value.slice(end));
      if (separator) end += separator[0].length;
    }
    pos = Math.max(start, end);
    return { start, end: pos, test };
  });
}

export function wholeLines(value: string, start: number, end: number) {
  return (!start || value[start - 1] === '\n') && (end === value.length || value[end - 1] === '\n');
}

// Logs occupy display space but consume no answer characters. Never associate a
// log with a test just because it falls on a shared stdout boundary.
export function outputBands(batch?: Multitest, logs: readonly Band[] = []): Band[] {
  const bands: Band[] = [];
  let shift = 0, next = 0;
  for (const [test, part] of (batch?.iterations ?? []).entries()) {
    let start = part.outputStart + shift;
    const end = part.outputStart + part.output.length;
    while (next < logs.length && logs[next].start < end + shift) {
      const log = logs[next++];
      if (start < log.start) bands.push({ start, end: log.start, test });
      bands.push({ ...log, debug: true });
      shift += log.end - log.start;
      start = Math.max(start + log.end - log.start, log.end);
    }
    if (start < end + shift) bands.push({ start, end: end + shift, test });
  }
  for (; next < logs.length; next++) bands.push({ ...logs[next], debug: true });
  return bands;
}
