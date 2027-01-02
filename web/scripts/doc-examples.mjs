// Presentation helpers for the reference pages gen-ref.mjs writes. What a
// doc says (facts, examples, prose) comes parsed from `cpl doc`.

import { plainMath } from '../lib/plain-math.ts';

// The leading statements a type's examples share: of the prefixes that at
// least two examples start with, the one that hides the most lines.
export function commonSetup(examples) {
  let best = [];
  let saved = 0;
  for (const e of examples)
    for (let k = 1; k <= e.setup.length; k++) {
      const head = e.setup.slice(0, k);
      const n = examples.filter((x) => head.every((st, i) => x.setup[i] === st)).length;
      if (n >= 2 && n * k > saved) {
        best = head;
        saved = n * k;
      }
    }
  return best;
}

// Math in docs is LaTeX in `\( ... \)`; the site renders it with KaTeX at
// build time as `$$...$$` (remark-math, single dollars off). Code spans and
// fences are left alone.
const outsideCode = (text, f) =>
  text
    .split(/(```[\s\S]*?```|`[^`\n]*`)/)
    .map((part, i) => (i % 2 ? part : f(part)))
    .join('');

// A cost written before the convention, `O(n log n)`, as LaTeX.
function legacyTex(inner) {
  return inner
    .replace(/\bsqrt\(([^()]*)\)/g, '\\sqrt{$1}')
    .replace(/√\(([^()]*)\)/g, '\\sqrt{$1}')
    .replace(/√(\w+)/g, '\\sqrt{$1}')
    .replace(/\blog\b/g, '\\log')
    .replace(/[·*]/g, '\\cdot ')
    .replace(/α/g, '\\alpha')
    .replace(/²/g, '^2')
    .replace(/³/g, '^3')
    .replace(/\^(\w{2,}|\([^)]*\))/g, (_, e) => `^{${e.replace(/^\(|\)$/g, '')}}`)
    .replace(/(\\log|\\alpha|\\sqrt)\s+/g, '$1 ');
}

function balancedEnd(s, open) {
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    if (s[i] === '(') depth++;
    else if (s[i] === ')' && --depth === 0) return i;
  }
  return -1;
}

export function texSpans(text, { legacyCost = false } = {}) {
  return outsideCode(text, (part) => {
    let s = part.replace(/\\\(([\s\S]*?)\\\)/g, (_, tex) => `$$${tex.trim()}$$`);
    if (!legacyCost || part.includes('\\(')) return s;
    let out = '';
    for (let i = 0; i < s.length; ) {
      const m = /\b[OΘΩ]\(/.exec(s.slice(i));
      if (!m) {
        out += s.slice(i);
        break;
      }
      const start = i + m.index;
      const end = balancedEnd(s, start + 1);
      if (end < 0) {
        out += s.slice(i);
        break;
      }
      const head = { O: 'O', 'Θ': '\\Theta', 'Ω': '\\Omega' }[s[start]];
      out += s.slice(i, start) + `$$${head}(${legacyTex(s.slice(start + 2, end))})$$`;
      i = end + 1;
    }
    return out;
  });
}

// Validation and rendering use the same spans, leaving literal code alone.
const math = /\$\$([^$]+)\$\$/g;

export function mathSpans(text) {
  const spans = [];
  outsideCode(text, (part) => {
    for (const match of part.matchAll(math)) spans.push(match[1]);
    return part;
  });
  return spans;
}

export function plainSpans(text) {
  return outsideCode(text, (part) =>
    part.replace(math, (_, tex) => plainMath(tex).replace(/\s*·\s*/g, ' · ')),
  );
}
