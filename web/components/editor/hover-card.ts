// The hover card (handbook/design/ux/editor-hover.md): a name's head, then its doc in labelled
// sections, each findable by shape. The language server sends the parts; this lays them out.

/** A hover's `card`: the head and the doc in parts (`Card` of crates/cpl-api/schema.json). */
export type Card = {
  title: string;
  type?: string;
  /** What tells it from its neighbours, for a row. */
  short?: string;
  summary?: string;
  more?: string;
  params?: { name: string; ty?: string; default?: string; text?: string }[];
  examples?: string[];
  facts?: { label: string; text: string }[];
  related?: { name: string; why?: string }[];
  members?: { kind: "Field" } | { kind: "Returns" | "Fields"; value: CardFields };
};

type CardFields = {
  owner: { module: string; name: string };
  args: string[];
  rows: { name: string; ty: string; text?: string }[];
  methods: { name: string; params: string[]; text?: string; cost?: string }[];
};

/** What the card needs of the editor: its colours, its inline text, where a name's entry is. */
export type CardTools = {
  /** Code as the editor colours it. */
  code: (text: string, typeEntry?: (name: string) => string | undefined) => HTMLElement;
  /** Doc text into `into`: code spans, links and math. */
  inline: (into: HTMLElement, text: string) => void;
  /** The docs page of a std name, if it has one. */
  entry: (name: string) => string | undefined;
};

const LABELS: Record<string, string> = {
  cost: "Cost",
  empty: "Empty",
  traps: "Traps",
  ties: "Ties",
  order: "Order",
};

// A head longer than this breaks one parameter per line.
const HEAD_WIDTH = 72;

const el = <K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  parent?: HTMLElement,
) => {
  const e = document.createElement(tag);
  e.className = className;
  parent?.appendChild(e);
  return e;
};

/** `fn f(a: A, b: B) -> R` with one parameter per line once it is too long for one. */
export function brokenHead(title: string): string {
  if (title.length <= HEAD_WIDTH || title.includes("\n")) return title;
  const open = title.indexOf("(");
  if (open < 0) return title;
  let depth = 0;
  let close = -1;
  const cuts: number[] = [];
  for (let i = open; i < title.length; i++) {
    const c = title[i];
    if ("([{<".includes(c)) depth++;
    // `->` and `=>` close nothing.
    else if (")]}".includes(c) || (c === ">" && !"-=".includes(title[i - 1]))) depth--;
    else if ((c === "," || c === ";") && depth === 1) cuts.push(i);
    if (depth === 0) {
      close = i;
      break;
    }
  }
  if (close < 0 || !cuts.length) return title;
  const parts: string[] = [];
  let from = open + 1;
  for (const cut of cuts) {
    parts.push(title.slice(from, cut + 1).trim());
    from = cut + 1;
  }
  parts.push(title.slice(from, close).trim());
  return `${title.slice(0, open + 1)}\n${parts.map((p) => `  ${p}`).join("\n")}\n${title.slice(close)}`;
}

/** A name as code, a link to its entry where it has one. */
function named(name: string, url: string | undefined, parent: HTMLElement) {
  const code = document.createElement("code");
  code.textContent = name;
  if (!url) return void parent.appendChild(code);
  const a = parent.appendChild(document.createElement("a"));
  a.href = url;
  a.target = "_blank";
  a.rel = "noopener";
  a.appendChild(code);
}

function section(body: HTMLElement, label: string) {
  const s = el("section", "cm-card-section", body);
  el("h4", "cm-card-label", s).textContent = label;
  return s;
}

function access(parent: HTMLElement) {
  el("span", "cm-card-access", parent).textContent = "field · O(1)";
}

function fields(body: HTMLElement, label: string, fields: CardFields, tools: CardTools) {
  const { owner, args, rows, methods } = fields;
  const s = section(body, label);
  const type = el("div", "cm-card-owner", s);
  named(owner.name, tools.entry(owner.name), type);
  if (args.length) el("code", "", type).textContent = `<${args.join(", ")}>`;
  const list = el("dl", "cm-card-fields", s);
  for (const row of rows) {
    const term = el("dt", "", list);
    named(row.name, tools.entry(`${owner.name}.${row.name}`), term);
    el("code", "cm-card-field-type", term).textContent = row.ty;
    access(term);
    const desc = el("dd", "", list);
    if (row.text) tools.inline(desc, row.text);
  }
  if (!methods.length) return;
  const more = el("details", "cm-card-examples", s);
  el("summary", "", more).textContent = `Methods (${methods.length})`;
  const calls = el("dl", "cm-card-fields", more);
  for (const method of methods) {
    const term = el("dt", "", calls);
    named(`${method.name}(${method.params.join(", ")})`, tools.entry(`${owner.name}.${method.name}`), term);
    if (method.cost) tools.inline(el("span", "cm-card-cost", term), method.cost);
    const desc = el("dd", "", calls);
    if (method.text) tools.inline(desc, method.text);
  }
}

// The share of the window's height a card may take.
const TALLEST = 0.6;
const SHORTEST = 160;

/** Keeps a card that opens below its name inside `space`: its sections scroll, its foot stays. */
export function fit(card: HTMLElement, space: { bottom: number }) {
  const tip = card.closest<HTMLElement>(".cm-tooltip") ?? card;
  const most = window.innerHeight * TALLEST;
  const room = tip.classList.contains("cm-tooltip-below") ? space.bottom - tip.getBoundingClientRect().top - 8 : most;
  card.style.maxHeight = `${Math.max(SHORTEST, Math.min(most, room))}px`;
}

/** The card of `card`, with a Docs link to `page` in its foot. */
export function hoverCard(card: Card, page: string | undefined, tools: CardTools): HTMLElement {
  const root = el("div", "cm-lsp-doc cm-hover-card");
  const content = el("div", "cm-card-content", root);
  const head = el("header", "cm-card-head", content);
  const signature = tools.code(brokenHead(card.title), page ? tools.entry : undefined);
  head.appendChild(signature).classList.add("cm-card-title");
  if (card.members?.kind === "Field") access(head);
  // Its type, or what this call made of each type parameter (`V = Node, W = Int`).
  if (card.type) head.appendChild(tools.code(card.type)).classList.add("cm-card-here");
  if (card.summary) tools.inline(el("p", "cm-card-summary", head), card.summary);

  const body = el("div", "cm-card-body", content);
  const told = (card.params ?? []).filter((p) => p.text);
  if (told.length) {
    const rows = el("dl", "cm-card-rows", section(body, "Parameters"));
    for (const p of card.params ?? []) {
      const name = el("dt", "", rows);
      name.appendChild(document.createElement("code")).textContent = p.name;
      const what = el("dd", "", rows);
      if (p.text) tools.inline(what, p.text);
      if (p.default !== undefined) {
        const d = el("span", "cm-card-default", what);
        d.append(p.text ? " · default " : "default ");
        d.appendChild(document.createElement("code")).textContent = p.default;
      }
    }
  }
  if (card.members && card.members.kind !== "Field") {
    fields(body, card.members.kind, card.members.value, tools);
  }
  if (card.examples?.length) {
    const s = section(body, "Example");
    const [first, ...more] = card.examples;
    s.appendChild(tools.code(first)).classList.add("cm-card-example");
    if (more.length) {
      const details = el("details", "cm-card-examples", s);
      el("summary", "", details).textContent = `${more.length} more example${more.length === 1 ? "" : "s"}`;
      for (const code of more) details.appendChild(tools.code(code)).classList.add("cm-card-example");
    }
  }
  if (card.facts?.length) {
    const rows = el("dl", "cm-card-rows cm-card-facts", el("section", "cm-card-section", body));
    for (const f of card.facts) {
      const dt = el("dt", "cm-card-label", rows);
      dt.textContent = LABELS[f.label] ?? f.label;
      dt.dataset.fact = f.label;
      const dd = el("dd", "", rows);
      // A fact that is one piece of code reads as code, a statement per line.
      const code = /^`([^`]+)`$/.exec(f.text.trim());
      if (code) dd.appendChild(tools.code(code[1].split(/;\s+/).join("\n"))).classList.add("cm-card-example");
      else tools.inline(dd, f.text);
    }
  }
  if (card.related?.length) {
    const list = el("ul", "cm-card-related", section(body, "Related"));
    for (const r of card.related) {
      const li = el("li", "", list);
      named(r.name, tools.entry(r.name), li);
      if (r.why) tools.inline(el("span", "cm-card-why", li), r.why);
    }
  }
  if (card.more) {
    const s = section(body, "More");
    for (const para of card.more.split(/\n\s*\n/)) tools.inline(el("p", "", s), para.trim());
  }
  if (!body.childElementCount) body.remove();

  if (page) {
    const foot = el("footer", "cm-card-foot", root);
    const a = el("a", "", foot);
    a.href = page;
    a.target = "_blank";
    a.rel = "noopener";
    a.textContent = "Docs ↗";
  }
  return root;
}
