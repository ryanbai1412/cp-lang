import { plainMath } from "@/lib/plain-math";
import { highlightCode, tags } from "@lezer/highlight";
import { cpHighlight, cpLanguage } from "./cp-language";
import { type Card, hoverCard } from "./hover-card";
import { navigableCard } from "./card-navigation";
import type { Location, Position } from "./lsp-types";

// The server's Markdown, as DOM nodes and never as HTML: fenced code, inline
// code, links and paragraphs are all hover and completion docs use.
// Use the reference's fonts and operator spacing. Until KaTeX loads (or offline),
// show the same readable notation as search, not the TeX source.
function math(tex: string): HTMLElement {
  const span = document.createElement("span");
  span.textContent = plainMath(tex);
  void import("katex")
    .then(({ default: katex }) => {
      span.innerHTML = katex.renderToString(tex);
    })
    .catch(() => null);
  return span;
}

// Code as the editor colours it, in the editor's classes.
function highlighted(code: string, typeEntry?: (name: string) => string | undefined): HTMLElement {
  const pre = document.createElement("pre");
  const typeClass = cpHighlight.style([tags.typeName]);
  let offset = 0;
  highlightCode(
    code,
    cpLanguage.parser.parse(code),
    cpHighlight,
    (text, classes) => {
      // `G.Arc` names an associated type of G, not std.flow.Arc.
      const url = classes === typeClass && code[offset - 1] !== "." ? typeEntry?.(text) : undefined;
      offset += text.length;
      if (!classes) return void pre.append(text);
      const span = document.createElement("span");
      span.className = classes;
      span.textContent = text;
      if (!url) return void pre.appendChild(span);
      const a = pre.appendChild(document.createElement("a"));
      a.href = url;
      a.target = "_blank";
      a.rel = "noopener";
      a.appendChild(span);
    },
    () => {
      offset++;
      pre.append("\n");
    },
  );
  return pre;
}

// Doc text into `into`: math, code spans and links. A code span that `entry` knows links there.
export function inline(into: HTMLElement, line: string, entry?: (name: string) => string | undefined) {
  const anchor = (href: string) => {
    const a = into.appendChild(document.createElement("a"));
    a.href = href.replace(/^https:\/\/cp-lang\.org/, "");
    a.target = "_blank";
    a.rel = "noopener";
    return a;
  };
  for (const part of line.split(/(\\\([\s\S]+?\\\)|`[^`]+`|\[[^\]]+\]\([^)\s]+\))/)) {
    const link = /^\[([^\]]+)\]\(([^)\s]+)\)$/.exec(part);
    if (part.startsWith("\\(")) {
      into.appendChild(math(part.slice(2, -2).trim()));
    } else if (part.startsWith("`") && part.endsWith("`") && part.length > 1) {
      const name = part.slice(1, -1);
      const url = into.tagName === "A" ? undefined : entry?.(name);
      (url ? anchor(url) : into).appendChild(document.createElement("code")).textContent = name;
    } else if (link) {
      inline(anchor(link[2]), link[1]);
    } else if (part) into.appendChild(document.createTextNode(part));
  }
}

export function markdown(source: string): HTMLElement {
  const root = document.createElement("div");
  root.className = "cm-lsp-doc";
  source.split(/(```\w*\n[\s\S]*?```)/).forEach((block) => {
    const code = /^```\w*\n([\s\S]*?)\n?```$/.exec(block);
    if (code) {
      root.appendChild(highlighted(code[1]));
      return;
    }
    for (const para of block.split(/\n\s*\n/))
      if (para.trim())
        inline(root.appendChild(document.createElement("p")), para.trim());
  });
  return root;
}

function docIndex<T>() {
  const cache = new Map<string, Promise<Record<string, T>>>();
  return (index: string) => {
    const cached = cache.get(index);
    if (cached) return cached;
    const pending: Promise<Record<string, T>> = fetch(`/std-docs/${index}.json`)
      .then((r) => {
        if (!r.ok) throw new Error(r.statusText);
        return r.json();
      })
      .catch(() => {
        cache.delete(index);
        return {};
      });
    cache.set(index, pending);
    return pending;
  };
}
const docLinks = docIndex<string>();
const docCards = docIndex<Card>();
export const stdNames = () => docLinks("names");

export const stdTarget = (loc: Location | null) => {
  if (!loc) return null;
  const std = /\/std\/(?:(.+)\.cp)?$/.exec(loc.uri);
  return std ? { module: std[1]?.replace(/\//g, ".") ?? null, start: loc.range.start } : null;
};

// Several fields can share one declaration line. Never guess a nearby item.
export async function stdPage({ module, start }: { module: string | null; start: Position }) {
  if (module === null) return "/docs/ref/std";
  const definitions = await docLinks(`definitions/${module}`);
  const anchor = definitions[`${start.line}:${start.character}`];
  return `/docs/ref/std/${module}${anchor ? `#${anchor}` : ""}`;
}

function cardTools(card: Card, known: Record<string, string>, own?: string, page?: string) {
  const fields = card.members && card.members.kind !== "Field" ? card.members.value : undefined;
  const entry = (name: string) => {
    if (name === own || (page && known[name] === page)) return undefined;
    if (fields) {
      const owner = fields.owner;
      const member = fields.rows.some((f) => f.name === name) || fields.methods.some((m) => m.name === name);
      if (member || name === owner.name || name.startsWith(`${owner.name}.`)) {
        // Never link a local Paths to std.graph, or Paths.back to std.range.back.
        const target = known[member ? `${owner.name}.${name}` : name];
        return owner.module.startsWith("std.") && target?.startsWith(`/docs/ref/std/${owner.module.slice(4)}#`)
          ? target
          : undefined;
      }
    }
    return Object.hasOwn(known, name) ? known[name] : undefined;
  };
  return { code: highlighted, inline: (into: HTMLElement, t: string) => inline(into, t, entry), entry };
}

export function editorCard(card: Card, page: string | undefined, known: Record<string, string>, own?: string) {
  const root = hoverCard(card, page, cardTools(card, known, own, page));
  return navigableCard(root, async (module, anchor) => {
    const cards = await docCards(`cards/${module}`);
    return Object.hasOwn(cards, anchor) ? cards[anchor] : undefined;
  }, (next, url) => hoverCard(next, url, cardTools(next, known, undefined, url)));
}
