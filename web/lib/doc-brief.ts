type Argument = { name: string; label: string | null; default: string | null; variadic: boolean; mode: string };

// Omit defaults; arguments following a skipped positional need their labels.
export function callForm(item: { kind: string; name: string; arguments: Argument[] }, name: string) {
  if (item.kind === 'field') return `self.${item.name}`;
  if (item.kind !== 'fn') return '';
  const args = [];
  let skipped = false;
  for (const p of item.arguments) {
    if (p.name === 'self') {
      name = `self.${item.name}`;
    } else if (p.default !== null) {
      skipped = true;
    } else if (p.variadic) {
      // `..xs` declares a pack, but in a call it would be a range.
      args.push('arg1', 'arg2', '…');
    } else {
      const label = p.label ?? (skipped ? p.name : '');
      const value = `${p.mode === 'mut' ? 'mut ' : ''}${p.name}`;
      args.push(label ? `${label}: ${value}` : value);
    }
  }
  return `${name}(${args.join(', ')})`;
}

// Keep the first cost clause intact, including commas in math. An ellipsis
// signals further conditions or bounds in the full reference.
export function briefCost(cost: string) {
  const clause = /^(?:\\\([\s\S]*?\\\)|[^;,\\]|\\(?!\())+/.exec(cost)?.[0].trim() ?? cost;
  const math = /^\\\([\s\S]*?\\\)/.exec(clause)?.[0];
  const kept = math && clause.slice(math.length).trim().split(/\s+/).length > 2 ? math : clause;
  return kept.length < cost.trim().length ? `${kept} …` : kept;
}
