// TeX in plain text, as cpl_ide::plain::math writes it for a hover: `\(O(n \log n)\)` is
// `O(n log n)`. For text that is shown without a renderer, such as a search result's line.
const WORDS: [string, string][] = [
  ['\\lceil ', '⌈'], [' \\rceil', '⌉'], ['\\lfloor ', '⌊'], [' \\rfloor', '⌋'],
  ['\\sum', '∑'], ['\\prod', '∏'],
  ['\\lvert ', '|'], [' \\rvert', '|'], ['\\lvert', '|'], ['\\rvert', '|'],
  ['\\deg', 'deg'], ['\\log', 'log'], ['\\ln', 'ln'], ['\\min', 'min'], ['\\max', 'max'],
  ['\\cdot', '·'], ['\\times', '×'], ['\\alpha', 'α'], ['\\Theta', 'Θ'], ['\\Omega', 'Ω'],
  ['\\le', '≤'], ['\\ge', '≥'], ['\\infty', '∞'], ['\\,', ' '], ['\\;', ' '],
];
const SUP: Record<string, string> = {
  '0': '⁰', '1': '¹', '2': '²', '3': '³', '4': '⁴', '5': '⁵', '6': '⁶', '7': '⁷', '8': '⁸', '9': '⁹',
  '+': '⁺', '-': '⁻', n: 'ⁿ', i: 'ⁱ',
};

export function plainMath(tex: string): string {
  let s = tex.trim().replaceAll('\\_', '_');
  s = s.replace(/\\(?:mathit|mathrm|text)\{([^}]*)\}/g, '$1');
  s = s.replaceAll('\\sqrt ', '√').replace(/\\sqrt\{([^}]*)\}/g, '√$1');
  for (const [from, to] of WORDS) s = s.replaceAll(from, to);
  s = s.replace(/\^(?:\{([^}]*)\}|(.))/g, (_, braced: string | undefined, one: string | undefined) => {
    const e = braced ?? one ?? '';
    const sup = [...e].map((c) => SUP[c]);
    return sup.every(Boolean) ? sup.join('') : `^(${e})`;
  });
  return s.split(/\s+/).filter(Boolean).join(' ').replaceAll('( ', '(').replaceAll(' )', ')');
}

// Each math span of `text` in plain text: `\( ... \)` as written, `$$ ... $$` as MDX's
// structured data holds it.
export function plainMathSpans(text: string): string {
  return text.replace(/\\\(([\s\S]+?)\\\)|\$\$([\s\S]+?)\$\$/g, (_, a?: string, b?: string) =>
    plainMath(a ?? b ?? ''),
  );
}
