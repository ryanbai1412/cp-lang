import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

// Error pages come from the registry in crates/cpl-diag/src/registry.rs, the
// one source of every code's title, summary, explanation, trigger and fix.
// It is read as text: `cpl explain` returns in release 2.
export type ErrorCode = {
  code: string;
  title: string;
  summary: string;
  explanation: string;
  trigger: string;
  fix: string;
  mode: string;
  input: string;
};

const registry = join(process.cwd(), '..', 'crates/cpl-diag/src/registry.rs');
const fields = ['title', 'summary', 'explanation', 'trigger', 'fix', 'mode', 'input'] as const;
const escapes: Record<string, string> = { n: '\n', t: '\t', r: '\r', '0': '\0', '\\': '\\', '"': '"', "'": "'" };
const str = String.raw`"((?:[^"\\]|\\.)*)"`;

/** A Rust string literal's body, unescaped. */
export const unescape = (body: string) =>
  body.replace(/\\(u\{([0-9a-fA-F]+)\}|\n\s*|.)/g, (_, e: string, hex?: string) => {
    if (hex) return String.fromCodePoint(parseInt(hex, 16));
    if (e.startsWith('\n')) return '';
    if (!(e in escapes)) throw new Error(`errors: unknown escape \\${e} in ${registry}`);
    return escapes[e];
  });

/**
 * Every `CodeInfo { code: Code("E0301"), title: "...", ... }` of `text`, in order. A field is
 * a string literal or `include_str!("path")`, which `include` reads (relative to the registry).
 */
export function parseRegistry(text: string, include = (path: string) => readFileSync(join(dirname(registry), path), 'utf8')): ErrorCode[] {
  const out: ErrorCode[] = [];
  for (const [, body] of text.matchAll(/CodeInfo \{\s*(code: Code\("[A-Z]\d{4}"\),[\s\S]*?)\n\s*\},/g)) {
    const code = /code: Code\("([A-Z]\d{4})"\)/.exec(body)![1];
    const info: Record<string, string> = { code };
    for (const f of fields) {
      const m = new RegExp(`\\b${f}: (?:${str}|include_str!\\(${str}\\)),`).exec(body);
      if (!m) throw new Error(`errors: ${code} has no \`${f}\` string in ${registry}`);
      info[f] = m[1] !== undefined ? unescape(m[1]) : include(unescape(m[2]));
    }
    out.push(info as ErrorCode);
  }
  if (out.length === 0) throw new Error(`errors: no CodeInfo in ${registry}`);
  return out;
}

let cache: ErrorCode[] | null = null;

export function codes(): ErrorCode[] {
  cache ??= parseRegistry(readFileSync(registry, 'utf8'));
  return cache;
}

/** The codes with a page: errors, warnings and traps (lint pages return with `cpl lint`). */
export const shown = () => codes().filter((c) => !c.code.startsWith('L'));

// The families of spec/diagnostics.md. Lints (`L`) return with `cpl lint` in release 2.
export const families = [
  ['E00', 'Lexing'],
  ['E01', 'Parsing'],
  ['E02', 'Names'],
  ['E03', 'Types and domains'],
  ['E04', 'Mutation'],
  ['E05', 'Unsupported and removed'],
  ['E06', 'Lending'],
  ['E07', 'Traits and generics'],
  ['E08', 'Contexts, checks and fresh types'],
  ['E09', 'Numbers and layout'],
  ['W', 'Warnings'],
  ['R', 'Runtime traps'],
] as const;

export const familyOf = (code: string) => families.find(([prefix]) => code.startsWith(prefix));
