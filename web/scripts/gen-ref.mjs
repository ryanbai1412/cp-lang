// Enforces site/R1, site/R3, site/R4 (handbook/guidelines/site-checklist.md).
// Renders the reference under content/docs/ref/ (gitignored): spec/core,
// spec/lib and spec/tools as-is, and the library from `cpl doc --format json`.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import katex from 'katex';
import { commonSetup, mathSpans, plainSpans, splitTop, texSpans } from './doc-examples.mjs';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { cplBin } from './cpl-bin.mjs';
import { lspPool } from './cpl-lsp.mjs';

const web = dirname(dirname(fileURLToPath(import.meta.url)));
const repo = dirname(web);
const out = join(web, 'content/docs/ref');
const blob = 'https://github.com/ryanbai1412/cp-lang/blob/main';
const cpl = cplBin();
const failingList = join(web, 'doc-examples-failing.tsv');

rmSync(out, { recursive: true, force: true });
const write = (rel, text) => {
  mkdirSync(dirname(join(out, rel)), { recursive: true });
  writeFileSync(join(out, rel), text);
};
const yaml = (s) => JSON.stringify(s.replace(/`/g, ''));
const page = (title, description, body) =>
  `---\ntitle: ${yaml(title)}\ndescription: ${yaml(description)}\n---\n\n${body.trim()}\n`;

// Every math span must be LaTeX KaTeX can render; the build fails otherwise.
const mathErrors = [];
function checkMath(where, text) {
  for (const tex of mathSpans(text)) {
    try {
      katex.renderToString(tex, { throwOnError: true });
    } catch (e) {
      mathErrors.push(`${where}: \\(${tex}\\): ${e.message.split('\n')[0]}`);
    }
  }
  return text;
}

const specDirs = [
  ['core', 'Language', 'The normative CP Lang 0.3 specification.'],
  ['lib', 'Library families', 'How the library is organised, family by family.'],
  ['tools', 'Tools', 'The normative description of each tool.'],
];
const slugOf = (file) => basename(file, '.md');
const known = new Map();
for (const [dir] of specDirs) {
  const path = join(repo, 'spec', dir);
  if (!existsSync(path)) continue;
  for (const f of readdirSync(path)) if (f.endsWith('.md')) known.set(`${dir}/${f}`, `/docs/ref/${dir}/${slugOf(f)}`);
}

function rewriteLinks(text, dir) {
  return text.replace(/\]\((?!https?:|#|mailto:)([^)\s]+)\)/g, (_, target) => {
    const [path, hash = ''] = target.split('#');
    const parts = join(dir, path).split('/');
    const norm = parts.join('/');
    const local = known.get(norm);
    if (local) return `](${local}${hash ? `#${hash}` : ''})`;
    return `](${blob}/spec/${norm}${hash ? `#${hash}` : ''})`;
  });
}

// Each Language chapter that cites a spec/core chapter with <Spec> explains
// why that part is designed the way it is; the reference page links there.
const learnDir = join(web, 'content/learn/language');
const why = new Map();
for (const f of readdirSync(learnDir).filter((f) => f.endsWith('.mdx') && f !== 'index.mdx').sort()) {
  const src = readFileSync(join(learnDir, f), 'utf8');
  if (!src.includes("## Why it's designed this way")) continue;
  const title = /^title: "(.+)"$/m.exec(src)?.[1] ?? basename(f, '.mdx');
  for (const [, core] of src.matchAll(/<Spec file="core\/([0-9a-z-]+)"/g)) {
    const list = why.get(core) ?? [];
    const link = `[${title}](/learn/language/${basename(f, '.mdx')}#why-its-designed-this-way)`;
    if (!list.includes(link)) why.set(core, [...list, link]);
  }
}

const chapters = (links) =>
  links.length === 1 ? `the Language chapter ${links[0]}` : `the Language chapters ${links.slice(0, -1).join(', ')} and ${links.at(-1)}`;

const fenceLangs = new Set(['cp', 'cpp', 'java', 'rust', 'sh', 'json', 'text']);
let specPages = 0;
for (const [dir, title, description] of specDirs) {
  const path = join(repo, 'spec', dir);
  if (!existsSync(path)) continue;
  const files = readdirSync(path).filter((f) => f.endsWith('.md') && f !== 'README.md').sort();
  for (const f of files) {
    const src = readFileSync(join(path, f), 'utf8');
    const heading = /^# (.+)$/m.exec(src)?.[1] ?? slugOf(f);
    const body = checkMath(`spec/${dir}/${f}`, texSpans(rewriteLinks(src.replace(/^# .+\n/m, ''), dir))).replace(/^```(\w+)/gm, (_, lang) => '```' + (lang === 'python' ? 'cp' : fenceLangs.has(lang) ? lang : 'text'));
    const note =
      dir === 'core'
        ? `This is the normative specification ([source](${blob}/spec/${dir}/${f})). For a gentler introduction, start with the [tour](/docs/guides/tour).${why.has(slugOf(f)) ? ` The alternatives considered and why this design won are in ${chapters(why.get(slugOf(f)))}.` : ''}\n\n`
        : `Normative text from [spec/${dir}/${f}](${blob}/spec/${dir}/${f}).\n\n`;
    write(`${dir}/${slugOf(f)}.md`, page(heading, description, note + body));
    specPages++;
  }
  write(`${dir}/meta.json`, JSON.stringify({ title, pages: files.map(slugOf) }, null, 2));
}

const std = JSON.parse(
  execFileSync(cpl, ['doc', '--format', 'json', 'std'], {
    cwd: repo,
    encoding: 'utf8',
    maxBuffer: 64 << 20,
  }),
);

// What `cpl doc` read from an item's own doc (cpl_syntax::doc): its prose,
// its `cost:`/`traps:`/... facts in std/README.md order, and its `example:`
// lines. A field repeating its type's doc has none of its own.
function ownDoc(item, parentDoc) {
  if (!item.doc || item.doc === parentDoc) return { facts: [], examples: [], prose: '' };
  return {
    facts: Object.entries(item.facts).filter(([, v]) => v !== null).sort(([a], [b]) => factOrder.indexOf(a) - factOrder.indexOf(b)),
    examples: item.examples.filter((e) => !e.block),
    prose: item.prose,
  };
}
const factOrder = ['cost', 'traps', 'empty', 'ties', 'order'];
const hoverOrder = ['cost', 'empty', 'traps', 'ties', 'order'];

// Each `example:` line becomes a program: the module's import and the setup
// its type's examples share (collapsed), then its own statements and
// `print(expr)`; when the value can't be printed, `assert expr == value`,
// or `assert expr` for an example with no value, a claim that holds.
// Only a program that runs is shown runnable; the rest are listed.
function programs(e, module, shared) {
  const ownsShared = shared.length && shared.every((st, i) => e.setup[i] === st);
  const setup = [...(module === 'builtin' ? [] : [`use std.${module}.*`]), ...(ownsShared ? shared : [])].join('\n');
  const own = e.setup.slice(ownsShared ? shared.length : 0);
  // An `example:` that is prose, not code, runs nothing and is listed.
  const claim = e.value ? `assert ${e.expr} == ${e.value}` : `assert ${e.expr}`;
  // One tagged `(traps R0001)` or `(error E0309)` must stop with that code.
  if (e.code !== null && e.expect) return { e, setup, own, bodies: [[...own, claim].join('\n')] };
  const bodies = e.code === null ? [] : [[...own, `print(${e.expr})`]];
  if (e.code !== null) bodies.push([...own, claim]);
  return { e, setup, own, bodies: bodies.map((b) => b.join('\n')) };
}

// What runAll runs: the program, then its stated stdin after a NUL, then the code
// it must stop with after another.
const runKey = (setup, body, stdin, expect) =>
  `${setup}\n${body}\n${stdin || expect ? `\0${stdin ?? ''}` : ''}${expect ? `\0${expect}` : ''}`;

function renderExample(example, module, shared, ran, said, failing, at) {
  const { e, setup, own, bodies } = programs(example, module, shared);
  const body = bodies.find((b) => ran.get(runKey(setup, b, e.stdin, e.expect)));
  const result = e.value ? ['', `Result: \`${e.value}\``] : [];
  const input = e.stdin ? ` input="${e.stdin.replace(/\n/g, '\\n')}"` : '';
  if (body && e.expect) return [`\`\`\`cp rejects=${e.expect}${input}`, setup, body, '```', `Stops with \`${e.expect}\``, ''];
  if (body) return [`\`\`\`cp run compact${input}`, setup, '//---', body, '```', ...result, ''];
  const last = bodies.at(-1);
  failing.push([`${at}: ${e.text}`, last === undefined ? 'prose, not code' : said.get(runKey(setup, last, e.stdin, e.expect)) ?? '']);
  if (e.code === null) return [e.text, ''];
  return ['```cp', ...own, e.expr, '```', ...result, ''];
}

// The first sentence of a module's `//!` comment.
const moduleSummary = (m) => (m.prose ?? m.doc ?? '').split(/\n\s*\n/)[0].replace(/\s+/g, ' ').trim();

// The heading id fumadocs gives `### \`Rooted.up\``.
const slug = (anchor) => anchor.toLowerCase().replace(/[^\p{L}\p{N}_\- ]/gu, '').replace(/ /g, '-');

// [`up`] and [`text`](Rooted.up) become links to the item `cpl doc` resolved
// them to; plain `up` stays code, and a link to a URL is left alone.
function linked(text, links, own = new Set()) {
  const to = new Map(links.map((l) => [`${l.text}\0${l.path}`, `/docs/ref/std/${l.module}#${slug(l.anchor)}`]));
  const explicit = text.replace(/\[`([^`\]]+)`\](?:\(([\w.]+)\))?/g, (all, name, path) => {
    const url = to.get(`${name}\0${path ?? name}`);
    return url ? `[\`${name}\`](${url})` : all;
  });
  return autolinked(explicit, own);
}

// site/R5: a code span that is exactly an std item's name (`two_color`,
// `Prefix`, `Graph.directed`) links to its entry, as [`two_color`] would. A
// name more than one module defines stays code; so does code in a fence, and an entry's own
// member (`back` in `Paths`'s doc is its field, not `std/range`'s `back`).
const stdNames = new Map();
function autolinked(text, own = new Set()) {
  return text
    .split(/(^\s*```[^]*?^\s*```)/m)
    .map((part, i) =>
      i % 2
        ? part
        : part.replace(/(\[?)`([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?)`(?!\]|\()/g, (all, open, name, at, whole) => {
            // "Rust `HashMap`" names another language's item, not ours.
            const foreign = /\b(?:C\+\+|Python|Rust|ACL|Java)\s+$/.test(whole.slice(Math.max(0, at - 12), at));
            const url = !open && !foreign && !own.has(name) && stdNames.get(name);
            return url ? `[\`${name}\`](${url})` : all;
          }),
    )
    .join('');
}

// A type as code with each std type in it a link: `?[V]` [`Prefix`](…) `<Int>`.
function linkedType(type) {
  const parts = type.split(/([A-Za-z_]\w*)/);
  let out = '';
  let code = '';
  for (let i = 0; i < parts.length; i++) {
    const url = i % 2 && !parts[i - 1].endsWith('.') && stdNames.get(parts[i]);
    if (!url) {
      code += parts[i];
      continue;
    }
    if (code) out += cell(code);
    out += `[${cell(parts[i])}](${url})`;
    code = '';
  }
  return out + (code ? cell(code) : '');
}

// The type after a signature's top-level `->`, or ''.
function returnType(sig) {
  let depth = 0;
  for (let i = 0; i < sig.length; i++) {
    // `->`, `=>` and `<=` are arrows and comparisons, not angle brackets: `(v, d) => true`.
    const arrow = sig[i - 1] === '-' || sig[i - 1] === '=' || sig[i + 1] === '=';
    if ('([{'.includes(sig[i]) || (sig[i] === '<' && !arrow)) depth++;
    else if (')]}'.includes(sig[i]) || (sig[i] === '>' && !arrow)) depth--;
    else if (depth === 0 && sig.startsWith('->', i)) return sig.slice(i + 2).replace(/:\s*$/, '').trim();
  }
  return '';
}

// A fn's type parameters with their bounds, `<V, G: WeightedNext<V, W>>` as `G` → `WeightedNext<V, W>`.
function typeBounds(sig) {
  const m = /^(?:pub )?fn\s+\w+\s*</.exec(sig);
  const bounds = new Map();
  if (!m) return bounds;
  let depth = 1;
  let part = '';
  const parts = [];
  for (let i = m[0].length; i < sig.length && depth > 0; i++) {
    const c = sig[i];
    const arrow = sig[i - 1] === '-' || sig[i - 1] === '=';
    if ('([{'.includes(c) || (c === '<' && !arrow)) depth++;
    else if (')]}'.includes(c) || (c === '>' && !arrow)) depth--;
    if (depth === 0 || (depth === 1 && c === ',')) parts.push(part), (part = '');
    else part += c;
  }
  for (const p of parts) {
    const b = /^\s*(\w+)\s*:\s*(.+?)\s*$/.exec(p);
    if (b) bounds.set(b[1], b[2]);
  }
  return bounds;
}

// The parameters after `self` of a `fn` signature, as `[name, type, default]`.
function sigParams(sig) {
  if (!/^(pub )?(fn|law)\b/.test(sig)) return [];
  const open = sig.indexOf('(');
  let depth = 0;
  let close = -1;
  for (let i = open; open >= 0 && i < sig.length; i++) {
    if ('([{'.includes(sig[i])) depth++;
    else if (')]}'.includes(sig[i]) && --depth === 0) {
      close = i;
      break;
    }
  }
  if (close < 0) return [];
  return splitTop(sig.slice(open + 1, close), ',')
    .map((p) => p.trim())
    .filter((p) => p && !/^(mut )?self\b/.test(p))
    .map((p) => {
      const [head, ...dflt] = splitTop(p, ' = ');
      const colon = head.indexOf(':');
      return colon < 0 ? [head, '', dflt.join(' = ')] : [head.slice(0, colon).trim(), head.slice(colon + 1).trim(), dflt.join(' = ')];
    });
}

const cell = (code) => (code ? `\`${code.replace(/\|/g, '\\|')}\`` : '');

// A signature's parameters other than `self`, split at top-level commas.
function ownParams(sig) {
  const start = sig.indexOf('(');
  if (start < 0) return 0;
  const parts = [''];
  let depth = 0;
  for (let i = start; i < sig.length; i++) {
    const c = sig[i];
    if ('([<'.includes(c)) depth++;
    else if (')]>'.includes(c) && sig[i - 1] !== '-' && --depth === 0) break;
    if (depth === 1 && c === ',') parts.push('');
    else if (i > start) parts[parts.length - 1] += c;
  }
  return parts.map((p) => p.trim()).filter((p) => p && !/^(mut\s+)?self\b/.test(p)).length;
}

// `impl<V: Domain, S: Seq<A>> Next<V> for [V]S` without its parameter list: `impl Next<V> for [V]S`.
function implTitle(sig) {
  if (!sig.startsWith('impl<')) return sig;
  let depth = 0;
  for (let i = 4; i < sig.length; i++) {
    if (sig[i] === '<') depth++;
    else if (sig[i] === '>' && sig[i - 1] !== '-' && --depth === 0) return `impl ${sig.slice(i + 1).trim()}`;
  }
  return sig;
}

function renderItem(item, level, prefix, parentDoc, index, module, ctx, shared = []) {
  const name = prefix ? `${prefix}.${item.name}` : item.name;
  const { facts, examples, prose } = ownDoc(item, parentDoc);
  const own = new Set((item.members ?? []).map((x) => x.name));
  const plain = (text, cost = false) => linked(plainSpans(texSpans(text, { legacyCost: cost })), item.links ?? [], own);
  // The order of cpl_ide::plain::hover: prose, the first example as code, then the facts.
  const first = examples.find((e) => e.code !== null);
  const shown = first && ['```cpl', ...first.setup, first.value ? `${first.expr}  // ${first.value}` : first.expr, '```'].join('\n');
  const hoverFacts = [...facts].sort(([a], [b]) => hoverOrder.indexOf(a) - hoverOrder.indexOf(b));
  // `param name: what to pass` lines and `see:` entries (handbook/design/ux/docs-reference.md).
  const told = new Map((item.params ?? []).map((p) => [p.name, p.text]));
  const see = (item.see ?? []).map((x) => `\`${x.name}\`${x.why ? ` (${x.why})` : ''}`).join(' · ');
  for (const x of item.see ?? [])
    if (!stdNames.get(x.name) && !ctx.members.has(x.name)) ctx.unstructured.push(`${module}.${name}: \`see:\` names \`${x.name}\`, which is no std item`);
  const passed = (item.params ?? []).map((p) => `- \`${p.name}\`: ${plain(p.text)}`).join('\n');
  const hoverParts = [shown, ...hoverFacts.map(([k, v]) => `${k}: ${plain(v, k === 'cost')}`), see && `related: ${plain(see)}`];
  const hover = [prose && plain(prose), passed, ...hoverParts].filter(Boolean).join('\n\n');
  ctx.anchors.push([module, item.line, slug(name), hover]);
  // site/R4 (handbook/guidelines/site-checklist.md): an entry is a highlighted
  // signature, a parameter table, prose, then labelled rows; never one blob.
  const where = `${module}.${name}`;
  if (!item.signature?.trim()) ctx.unstructured.push(`${where}: no signature`);
  for (const l of prose.split('\n'))
    if (/^\s*(cost|empty|order|ties|traps)\s*:/i.test(l)) ctx.unstructured.push(`${where}: a \`${l.trim().split(':')[0]}:\` line left in the prose`);
  // An impl is titled by what it says, `impl Target<V> for V`, not by its type alone.
  const title = item.kind === 'impl' ? implTitle(item.signature ?? '') : name;
  if (!title.trim()) ctx.unstructured.push(`${module}: an entry with no heading (site/R25): ${item.signature}`);
  const lines = [`${'#'.repeat(level)} \`${title}\``, '', '```cp', item.signature, '```', ''];
  if (prose) lines.push(linked(ctx.math(prose, name), item.links ?? [], own), '');
  // site/R4: what it is, then how it's called, before the tables of what it takes and costs.
  if (examples.length) {
    lines.push(examples.length > 1 ? 'Examples:' : 'Example:', '');
    for (const e of examples) lines.push(...renderExample(e, module, shared, ctx.ran, ctx.said, ctx.failing, `${module}.${name}`));
  }
  const params = item.kind === 'fn' ? sigParams(item.signature) : [];
  if (item.kind === 'fn' && !params.length && ownParams(item.signature ?? ''))
    ctx.unstructured.push(`${where}: its parameters don't parse into a table: ${item.signature}`);
  const returns = item.kind === 'fn' ? returnType(item.signature ?? '') : '';
  if (params.length || returns) {
    const say = (n) => (told.size ? ` ${told.has(n.replace(/^mut /, '')) ? linked(ctx.math(told.get(n.replace(/^mut /, '')), name), item.links ?? [], own).replace(/\|/g, '\\|') : ''} |` : '');
    lines.push(`| Parameter | Type | Default |${told.size ? ' What to pass |' : ''}`, `|---|---|---|${told.size ? '---|' : ''}`);
    // A parameter typed by a bounded type parameter shows the bound: what `g: G` accepts.
    const bounds = typeBounds(item.signature ?? '');
    const shown = (t) => (bounds.has(t.trim()) ? `${t.trim()}: ${bounds.get(t.trim())}` : t);
    for (const [n, t, d] of params) lines.push(`| ${cell(n)} | ${linkedType(shown(t))} | ${d ? cell(d) : 'required'} |${say(n)}`);
    if (returns) lines.push(`| *returns* | ${linkedType(returns)} | |${told.size ? ' |' : ''}`);
    for (const n of told.keys())
      if (!params.some(([p]) => p.replace(/^mut /, '') === n)) ctx.unstructured.push(`${where}: \`param ${n}:\` names no parameter of ${item.signature}`);
    lines.push('');
  }
  // What spec/lib/inventory.md says it is called in C++, Python, Rust or ACL.
  const elsewhere = (item.aliases ?? []).map(cell).join(', ');
  const recipes = (!prefix && item.kind !== 'impl' && item.kind !== 'field' && ctx.recipes.get(item.name)) || [];
  // A fact that is a whole program (`empty: \`domain V = 0..2; ...; p[0] == None\``) is a code
  // block of one statement a line after the table, not a table cell wrapped mid-statement.
  const label = (k) => `**${k[0].toUpperCase()}${k.slice(1)}**`;
  const program = (v) => /^`[^`]+;\s[^`]+`$/.test(v.trim());
  const rows = facts.filter(([k, v]) => k === 'cost' || !program(v));
  if (rows.length || elsewhere || recipes.length || see) {
    lines.push('| | |', '|---|---|');
    for (const [k, v] of rows)
      lines.push(`| ${label(k)} | ${linked(ctx.math(v, name, k === 'cost'), item.links ?? [], own).replace(/\|/g, '\\|')} |`);
    if (see) lines.push(`| **Related** | ${linked(see, item.links ?? [], own).replace(/\|/g, '\\|')} |`);
    if (elsewhere) lines.push(`| **Elsewhere** | ${elsewhere} |`);
    if (recipes.length) lines.push(`| **Recipes** | ${recipes.map(([title, at]) => `[${title}](/docs/guides/recipes#${at})`).join(', ')} |`);
    lines.push('');
  }
  for (const [k, v] of facts.filter((f) => !rows.includes(f)))
    lines.push(`${label(k)}:`, '', '```cp', ...statements(v.trim().slice(1, -1)), '```', '');
  lines.push(`[Source](${blob}/${ctx.paths[module]}${item.line ? `#L${item.line}` : ''})`, '');
  if (item.indexed) {
    index.push({ name, module, kind: item.kind, cost: facts.find(([k]) => k === 'cost')?.[1] ?? '' });
  }
  const memberShared = item.members?.length ? commonSetup(memberExamples(item)) : [];
  for (const m of item.members ?? []) {
    if (m.kind === 'field' && (!m.doc || m.doc === item.doc)) continue;
    lines.push(renderItem(m, Math.min(level + 1, 4), item.name, item.doc, index, module, ctx, memberShared));
  }
  return lines.join('\n');
}

// `a; f(b; c); "x; y"` as its top-level statements, split at each `;` outside brackets and strings.
function statements(code) {
  const out = [];
  let depth = 0, quote = '', start = 0;
  for (let i = 0; i < code.length; i++) {
    const c = code[i];
    if (quote) quote = c === quote && code[i - 1] !== '\\' ? '' : quote;
    else if (c === '"' || c === "'") quote = c;
    else if ('([{'.includes(c)) depth++;
    else if (')]}'.includes(c)) depth--;
    else if (c === ';' && depth === 0) {
      out.push(code.slice(start, i).trim());
      start = i + 1;
    }
  }
  return [...out, code.slice(start).trim()].filter(Boolean);
}

const memberExamples = (item) => (item.members ?? []).flatMap((m) => ownDoc(m, item.doc).examples);

// Runs every example program once on long-lived `cpl lsp` servers, remembering results by hash.
async function runAll(sources) {
  const cacheFile = join(web, 'node_modules/.cache/doc-examples-next.json');
  const cache = existsSync(cacheFile) ? JSON.parse(readFileSync(cacheFile, 'utf8')) : {};
  // A rebuilt cpl answers anew: the key names the binary, not just its path.
  const built = existsSync(cpl) ? `${statSync(cpl).mtimeMs}:${statSync(cpl).size}` : '';
  const key = (src) => createHash('sha1').update(`${cpl}\0${built}\0${src}`).digest('hex');
  const todo = [...sources].filter((src) => !(key(src) in cache));
  mkdirSync(dirname(cacheFile), { recursive: true });
  let next = 0;
  let ran = 0;
  const pool = lspPool();
  console.error(`gen-ref: running ${todo.length} of ${sources.size} doc example programs on ${cpl} lsp`);
  const one = async (src) => {
    const [program, stdin = '', expect] = src.split('\0');
    const r = await pool.run(program, stdin);
    const errors = (r.diagnostics ?? []).filter((d) => d.severity === 1);
    const stderr = r.kind === 'ran' ? r.stderr : errors.map((d) => `error[${d.code}]: ${d.message.split('\n')[0]}`).join('\n');
    const passed = r.kind === 'ran' && r.status === 'exit' && (r.exitCode ?? 0) === 0;
    const ok = expect ? !passed && (stderr.includes(`${expect}:`) || stderr.includes(`[${expect}]`)) : passed;
    const said = r.kind === 'timeout' ? 'timed out after 10s' : r.kind === 'error' ? r.message : stderr.split('\n').find((l) => l.trim()) ?? `${r.status} ${r.exitCode ?? ''}`;
    cache[key(src)] = { ok, said: ok ? '' : said.trim().replace(/\s+/g, ' ').slice(0, 200) };
    // Saved as it goes, so an interrupted run keeps what it learned.
    if (++ran % 64 === 0) writeFileSync(cacheFile, JSON.stringify(cache));
  };
  await Promise.all(Array.from({ length: 16 }, async () => {
    while (next < todo.length) await one(todo[next++]);
  }));
  pool.close();
  mkdirSync(dirname(cacheFile), { recursive: true });
  writeFileSync(cacheFile, JSON.stringify(cache));
  return new Map([...sources].map((src) => [src, cache[key(src)]]));
}

// Runs each example's first program, and the next only where the one before
// failed: most print, so the assert fallbacks rarely run.
async function runInTurn(tries, said) {
  const ran = new Map();
  for (let turn = 0; ; turn++) {
    const next = new Set(tries.filter((t) => t.length > turn && !t.slice(0, turn).some((src) => ran.get(src))).map((t) => t[turn]));
    if (!next.size) return ran;
    for (const [src, r] of await runAll(next)) {
      ran.set(src, r?.ok === true);
      said.set(src, r?.said ?? '');
    }
  }
}

const index = [];
// What a program can name: std's `pub` items, and the types the language
// itself declares (the `builtin` module, from the compiler's catalog).
// site/R22: a module page opens with what the module is for, the 3 to 5 entry points its
// `start:` names (each with its summary and cost), one example that runs, then the rest of
// its prose; the per-item reference follows.
function outline(m, ctx) {
  const [purpose, ...rest] = (m.prose ?? '').split(/\n\s*\n/);
  const entries = (m.start ?? []).map((name) => {
    const [owner, member] = name.split('.');
    const tops = m.items.filter((i) => i.name === owner && (isPublic(i) || i.kind === 'impl'));
    const top = tops.find((i) => i.kind !== 'impl');
    return [name, member ? tops.flatMap((i) => i.members ?? []).find((x) => x.name === member) : top];
  });
  const missing = entries.filter(([, item]) => !item).map(([name]) => name);
  for (const [name, item] of entries)
    if (item && (!item.summary?.trim() || /^\\\(O\(/.test(item.summary)))
      ctx.unstructured.push(`${m.name}.${name}: its summary doesn't say what it is (site/R22): ${item.summary || 'none'}`);
  // A module of fewer than 3 public entries names each of them (std/README.md).
  const owners = m.items.filter((i) => i.kind !== 'impl' && isPublic(i));
  const all = owners.length + m.items.flatMap((i) => owners.some((o) => o.name === i.name) ? (i.members ?? []).filter((x) => x.kind !== 'impl' && (isPublic(x) || owners.some((o) => o.name === i.name && o.kind === 'trait'))) : []).length;
  const [least, most] = all < 3 ? [all, all] : [3, 5];
  if (!purpose?.trim() || entries.length < least || entries.length > most || missing.length || !m.examples?.length)
    ctx.unstructured.push(`${m.name}: no outline (site/R22): purpose, \`start:\` with ${all < 3 ? `its ${all} public items` : '3 to 5 items'}${missing.length ? ` (no item ${missing.join(', ')})` : ''}, and an \`example:\``);
  // The purpose is the page's description, which the page shows under its title.
  ctx.math(purpose ?? '', m.name);
  const lines = ['## Start here', ''];
  for (const [name, item] of entries) {
    if (!item) continue;
    const text = (t) => linked(ctx.math(t.replace(/\s+/g, ' '), `${m.name}.${name}`), item.links ?? []);
    const cost = item.facts?.cost ? ` Cost: ${text(item.facts.cost)}.` : '';
    lines.push(`- [\`${name}\`](#${slug(name)}): ${text(item.summary ?? '')}${cost}`);
  }
  lines.push('', '## Example', '');
  if (m.examples?.length) lines.push(...renderExample(m.examples[0], m.name, [], ctx.ran, ctx.said, ctx.failing, `${m.name}#module`));
  const more = rest.join('\n\n').trim();
  if (more) lines.push('## Overview', '', linked(ctx.math(more, m.name), m.links ?? []), '');
  return lines;
}

const isPublic = (i) => i.kind === 'builtin' || /^pub\b/.test(i.signature);
const modules = std.modules.filter((m) => m.items.some(isPublic)).sort((a, b) => a.name.localeCompare(b.name));
{
  const seen = new Map();
  const add = (name, module) => seen.set(name, seen.has(name) && seen.get(name) !== module ? null : module);
  for (const m of modules)
    for (const i of m.items) {
      if (i.kind !== 'impl' && i.kind !== 'field' && isPublic(i)) add(i.name, m.name);
      for (const x of i.members ?? []) if (x.kind !== 'impl' && x.kind !== 'field') add(`${i.name}.${x.name}`, m.name);
    }
  for (const [name, module] of seen) if (module) stdNames.set(name, `/docs/ref/std/${module}#${slug(name)}`);
}

// site/R24 on the inventory: in a table row's CP Lang cell, a code span whose first name
// (past a one-letter receiver: `a.first_ge(x)`) is an std item links to its entry, so the
// C++/Python/algorithm table is a page of ways in.
{
  const file = join(out, 'lib/inventory.md');
  const linkSpan = (all, code) => {
    const name = code.match(/[A-Za-z_]\w*/g)?.find((w) => w.length > 1);
    const url = name && stdNames.get(name);
    return url ? `[\`${code}\`](${url})` : all;
  };
  const row = (line) => {
    if (!/^\|.*\|.*\|.*\|\s*$/.test(line) || /^\|[\s|:-]+\|\s*$/.test(line)) return line;
    const cells = line.split('|');
    cells[cells.length - 2] = cells[cells.length - 2].replace(/(?<!\[)`([^`]+)`/g, linkSpan);
    return cells.join('|');
  };
  if (existsSync(file)) writeFileSync(file, readFileSync(file, 'utf8').split('\n').map(row).join('\n'));
}
// Each example's programs, in the order renderExample tries them.
const tries = [];
const collect = (item, module, parentDoc, shared) => {
  for (const e of ownDoc(item, parentDoc).examples) {
    const { e: ex, setup, bodies } = programs(e, module, shared);
    tries.push(bodies.map((b) => runKey(setup, b, ex.stdin, ex.expect)));
  }
  const memberShared = item.members?.length ? commonSetup(memberExamples(item)) : [];
  for (const m of item.members ?? []) collect(m, module, item.doc, memberShared);
};
for (const m of modules) {
  for (const e of m.examples ?? []) {
    const { e: ex, setup, bodies } = programs(e, m.name, []);
    tries.push(bodies.map((b) => runKey(setup, b, ex.stdin, ex.expect)));
  }
  for (const i of m.items) collect(i, m.name, '', []);
}
// Each name a recipe's program uses, with the recipes that use it: its entry links them. A
// name most recipes use (`read`, `print`, `Int`) says nothing about any one of them.
function recipeUses() {
  const uses = new Map();
  let recipes = 0;
  const src = readFileSync(join(web, 'content/docs/guides/recipes.mdx'), 'utf8');
  for (const section of src.split(/^## /m).slice(1)) {
    recipes++;
    const heading = section.slice(0, section.indexOf('\n'));
    const title = heading.replace(/:.*$/, '').replaceAll('`', '');
    const at = heading.toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/ /g, '-');
    const code = [...section.matchAll(/```cp[^\n]*\n([\s\S]*?)```/g)].map((m) => m[1]).join('\n');
    // The names the program declares itself (`domain Row`, `let (h, w)`) are not std's.
    const own = new Set([...code.matchAll(/\b(?:domain|let|var|fn|for|if let)\s+\(?([\w\s,]+)/g)].flatMap((m) => m[1].split(/[\s,]+/)));
    for (const name of new Set(code.match(/[A-Za-z_]\w*/g) ?? []))
      if (!own.has(name)) uses.set(name, [...(uses.get(name) ?? []), [title, at]]);
  }
  return new Map([...uses].filter(([, rs]) => 2 * rs.length <= recipes));
}
const said = new Map();
const ctx = {
  recipes: recipeUses(),
  ran: await runInTurn(tries, said),
  said,
  failing: [],
  unstructured: [],
  // Every member's name: a `see:` may name a sibling (`peek` beside `top`).
  members: new Set(std.modules.flatMap((m) => m.items.flatMap((i) => (i.members ?? []).map((x) => x.name)))),
  anchors: [],
  paths: Object.fromEntries(std.modules.map((m) => [m.name, m.path])),
  math(text, where, cost = false) {
    return checkMath(where, texSpans(text, { legacyCost: cost }));
  },
};
for (const m of modules) {
  const fields = m.items.filter((i) => i.kind === 'field' || (i.kind !== 'impl' && !isPublic(i)));
  const body = [
    ...outline(m, ctx),
    '## Reference',
    '',
    `Generated from [${m.path}](${blob}/${m.path}) by \`cpl doc --format json\`.`,
    '',
    ...m.items.filter((i) => !fields.includes(i)).map((i) => renderItem(i, 3, '', '', index, m.name, ctx)),
  ].join('\n');
  write(`std/${m.name}.md`, page(m.name, plainSpans(texSpans(moduleSummary(m))) || `The ${m.name} module.`, body));
}
index.sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
const esc = (s) => s.replace(/\|/g, '\\|');
write(
  'std/index.md',
  page(
    'Library',
    `Every public item in the ${modules.length} modules of the 0.3 standard library.`,
    [
      `Generated from \`std\` by \`cpl doc --format json\`. Costs and traps follow the [doc standard](${blob}/std/README.md).`,
      '',
      '## Modules',
      '',
      ...modules.map((m) => `- [${m.name}](/docs/ref/std/${m.name}) (${m.items.length} items)${moduleSummary(m) ? `: ${linked(plainSpans(texSpans(moduleSummary(m))), m.links ?? [])}` : ''}`),
      '',
      '## A to Z',
      '',
      '| Item | Module | Cost |',
      '| --- | --- | --- |',
      ...index.map((i) => `| \`${esc(i.name)}\` | [${i.module}](/docs/ref/std/${i.module}) | ${esc(plainSpans(texSpans(i.cost, { legacyCost: true })))} |`),
    ].join('\n'),
  ),
);
write('std/meta.json', JSON.stringify({ title: 'Library', pages: ['index', ...modules.map((m) => m.name)] }, null, 2));
write(
  'meta.json',
  JSON.stringify({ title: 'Reference', pages: ['core', 'std', ...specDirs.slice(1).map(([d]) => d).filter((d) => existsSync(join(out, d)))] }, null, 2),
);
// Every `cp` block on the pages is `cpl fmt`'s layout of its code (signatures
// as `cpl doc` prints them, programs as built above), one `cpl fmt` call per
// batch; crates/cpl-fmt's docs test holds the result to it.
function formatBlocks() {
  const pages = [];
  const walk = (d) => {
    for (const f of readdirSync(d)) {
      const p = join(d, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (f.endsWith('.md')) pages.push(p);
    }
  };
  walk(out);
  const tmp = join(web, 'node_modules/.cache/ref-fmt');
  rmSync(tmp, { recursive: true, force: true });
  mkdirSync(tmp, { recursive: true });
  const blocks = [];
  const texts = pages.map((p) => {
    const lines = readFileSync(p, 'utf8').split('\n');
    for (let i = 0; i < lines.length; i++) {
      const m = /^(\s*)```cp\b/.exec(lines[i]);
      if (!m) continue;
      const end = lines.findIndex((l, j) => j > i && l.trimStart().startsWith('```'));
      const indent = m[1];
      const file = join(tmp, `b${blocks.length}.cp`);
      writeFileSync(file, lines.slice(i + 1, end).map((l) => l.slice(indent.length)).join('\n') + '\n');
      blocks.push({ lines, from: i + 1, to: end, indent, file });
      i = end;
    }
    return lines;
  });
  const files = blocks.map((b) => b.file);
  for (let i = 0; i < files.length; i += 500) {
    // A block that doesn't parse (a fragment, a sketch) is left as written.
    const r = spawnSync(cpl, ['fmt', ...files.slice(i, i + 500)], { encoding: 'utf8' });
    if (r.error) throw r.error;
  }
  // Replace from the last block up, so earlier line numbers hold.
  for (const b of blocks.reverse()) {
    const code = readFileSync(b.file, 'utf8').replace(/\n$/, '').split('\n');
    b.lines.splice(b.from, b.to - b.from, ...code.map((l) => (l ? b.indent + l : l)));
  }
  pages.forEach((p, i) => writeFileSync(p, texts[i].join('\n')));
  rmSync(tmp, { recursive: true, force: true });
}
formatBlocks();

// Each std item's source line, page anchor and doc text, one file per module,
// for a site editor's hover and go to definition (the wasm build carries no
// std doc comments).
const items = {};
for (const [module, line, anchor, doc] of ctx.anchors) (items[module] ??= []).push([line, anchor, doc]);
rmSync(join(web, 'public/std-docs'), { recursive: true, force: true });
mkdirSync(join(web, 'public/std-docs'), { recursive: true });
for (const [module, list] of Object.entries(items)) {
  list.sort((a, b) => a[0] - b[0]);
  writeFileSync(join(web, `public/std-docs/${module}.json`), JSON.stringify(list));
}
// site/R1: every std example runs on cpl. One it refuses or gets wrong is a gap,
// listed in doc-examples-failing.tsv with the lane that owns its module and what
// cpl said. The build fails on a failing example the list lacks or a row whose
// example now runs; GEN_REF_WRITE=1 rewrites the list from this run.
const header = '# id\towner\twhat cpl said';
const listed = new Map(
  (existsSync(failingList) ? readFileSync(failingList, 'utf8').split('\n') : [])
    .filter((l) => l.trim() && !l.startsWith('#'))
    .map((l) => l.split('\t'))
    .map(([id, owner, what]) => [id, { owner, what }]),
);
const lanes = new Map();
const laneOf = (id) => {
  const module = id.split(/[.#:]/)[0];
  const path = ctx.paths[module] ?? 'std/prelude.cp';
  if (!lanes.has(path)) {
    const out = execFileSync('git', ['log', '-1', '--format=%(trailers:key=Lane,valueonly,separator=)', '--', path], { cwd: repo, encoding: 'utf8' }).trim();
    lanes.set(path, out || '?');
  }
  return lanes.get(path);
};
const failingIds = new Set(ctx.failing.map(([id]) => id));
const unlisted = ctx.failing.filter(([id]) => !listed.has(id));
const fixed = [...listed.keys()].filter((id) => !failingIds.has(id));
if (process.env.GEN_REF_WRITE) {
  const rows = ctx.failing
    .map(([id, what]) => [id, listed.get(id)?.owner ?? laneOf(id), what.replace(/\t/g, ' ')])
    .sort((a, b) => a[0].localeCompare(b[0]));
  writeFileSync(failingList, [header, ...rows.map((r) => r.join('\t'))].join('\n') + '\n');
  console.log(`gen-ref: wrote ${rows.length} rows to ${failingList.slice(repo.length + 1)}`);
}
console.log(`ref: ${specPages} spec pages, ${modules.length} library modules, ${index.length} items; examples: ${ctx.ran.size} programs, ${ctx.failing.length} shown static (listed in ${failingList.slice(repo.length + 1)})`);
if (!process.env.GEN_REF_WRITE && unlisted.length)
  console.error(`gen-ref: ${unlisted.length} std doc examples cpl refuses or gets wrong that ${failingList.slice(repo.length + 1)} doesn't list (fix them; GEN_REF_WRITE=1 lists them, a signed raise):\n${unlisted.map(([id, what]) => `${id}\n    ${what}`).join('\n')}`);
if (!process.env.GEN_REF_WRITE && fixed.length)
  console.error(`gen-ref: ${fixed.length} listed std doc examples now run on cpl; delete their rows (GEN_REF_WRITE=1):\n${fixed.join('\n')}`);
if (ctx.unstructured.length) console.error(`gen-ref: ${ctx.unstructured.length} std entries don't render as structure (site/R4):\n${ctx.unstructured.slice(0, 20).join('\n')}`);
if ((!process.env.GEN_REF_WRITE && (unlisted.length || fixed.length)) || ctx.unstructured.length) process.exit(1);

// site/R26: every public std item's entry has the parts a reader needs: a summary, an
// example, and for a function its cost. An impl's methods count once, on their trait or
// type. An entry that lacks one is a gap, listed in doc-layout-gaps.tsv; the build fails on
// a gap the list lacks or a row whose entry is now whole; GEN_REF_WRITE=1 rewrites the list.
const gapsList = join(web, 'doc-layout-gaps.tsv');
const required = {
  summary: () => true,
  example: (i) => i.kind !== 'type',
  cost: (i) => i.kind === 'fn',
};
const has = {
  summary: (i) => Boolean(i.summary),
  example: (i) => Boolean(i.examples?.length),
  cost: (i) => Boolean(i.facts?.cost),
};
const gaps = new Map();
const kinds = new Set(['fn', 'struct', 'enum', 'trait', 'type']);
const walk = (i, path, inImpl) => {
  const id = i.kind === 'impl' ? path : `${path}.${i.name}`;
  if (i.public && !inImpl && kinds.has(i.kind)) {
    const lacks = Object.keys(required).filter((p) => required[p](i) && !has[p](i));
    if (lacks.length) gaps.set(id, [...new Set([...(gaps.get(id) ?? []), ...lacks])]);
  }
  for (const m of i.members ?? []) walk(m, id, inImpl || i.kind === 'impl');
};
for (const m of std.modules) for (const i of m.items) walk(i, m.name, false);
const gapsHeader = '# std item\twhat its entry lacks (site/R26)';
const gapsListed = new Map(
  (existsSync(gapsList) ? readFileSync(gapsList, 'utf8').split('\n') : [])
    .filter((l) => l.trim() && !l.startsWith('#'))
    .map((l) => l.split('\t'))
    .map(([id, lacks]) => [id, new Set(lacks.split(', '))]),
);
const newGaps = [...gaps].flatMap(([id, lacks]) => lacks.filter((p) => !gapsListed.get(id)?.has(p)).map((p) => `${id}: ${p}`));
const filled = [...gapsListed].flatMap(([id, lacks]) => [...lacks].filter((p) => !gaps.get(id)?.includes(p)).map((p) => `${id}: ${p}`));
if (process.env.GEN_REF_WRITE) {
  const rows = [...gaps].sort(([a], [b]) => a.localeCompare(b)).map(([id, lacks]) => `${id}\t${lacks.join(', ')}`);
  writeFileSync(gapsList, [gapsHeader, ...rows].join('\n') + '\n');
  console.log(`gen-ref: wrote ${rows.length} rows to ${gapsList.slice(repo.length + 1)}`);
}
const gapCount = [...gaps.values()].reduce((n, l) => n + l.length, 0);
console.log(`ref: layout: ${gapCount} missing parts across ${gaps.size} std items (listed in ${gapsList.slice(repo.length + 1)})`);
if (!process.env.GEN_REF_WRITE && newGaps.length)
  console.error(`gen-ref: ${newGaps.length} std entries lack a part ${gapsList.slice(repo.length + 1)} doesn't list (site/R26: give each a summary, an example and, for a function, a cost):\n${newGaps.slice(0, 40).join('\n')}`);
if (!process.env.GEN_REF_WRITE && filled.length)
  console.error(`gen-ref: ${filled.length} listed std doc gaps are filled; delete them (GEN_REF_WRITE=1):\n${filled.slice(0, 40).join('\n')}`);
if (!process.env.GEN_REF_WRITE && (newGaps.length || filled.length)) process.exit(1);
if (mathErrors.length) {
  console.error(`gen-ref: ${mathErrors.length} math spans KaTeX can't render:\n${mathErrors.slice(0, 20).join('\n')}`);
  process.exit(1);
}
