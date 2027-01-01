// A completion row (handbook/design/ux/editor-completion.md): icon, name, the type it gives,
// what it costs, what it does. The language server sends the parts; this lays them out.
import type { Completion } from "@codemirror/autocomplete";
import type { Card } from "./hover-card";
import { briefCost } from "../../lib/doc-brief";

/** What a row shows after its name. */
export type Row = {
  /** A fn's result type, a field's or local's type; else the server's one-line detail. */
  gives?: string;
  /** The doc's cost, math as written; a stored field's is O(1). */
  cost?: string;
  field: boolean;
  /** A few words on what it does. */
  gloss?: string;
  /** The std module an item outside the file's view comes from. */
  from?: string;
  /** Alternative spelling the typed text matched, like `C++ lower_bound` or `operator in`. */
  alias?: string;
};

const FIELD = 5;

// The first sentence, without its full stop: code spans and math are never split.
const sentence = (text: string) =>
  /^(?:`[^`]*`|\\\([\s\S]*?\\\)|[^.!?`\\]|\\(?!\()|[.!?](?!\s|$))+/.exec(text.trim())?.[0];

/** The row of a server's item. */
export function row(item: {
  kind?: number;
  detail?: string;
  gives?: string;
  card?: Card;
  alias?: { lib: string; name: string };
  additionalTextEdits?: { newText: string }[];
}): Row {
  const field = item.kind === FIELD;
  const stated = item.card?.facts?.find((f) => f.label === "cost")?.text;
  // An edit can replace just the names in a group. The detail always
  // carries the qualified name, including when a use already exists.
  const use = item.additionalTextEdits?.length
    ? /^use ([\w.]+)\./.exec(item.detail ?? "")?.[1]
    : undefined;
  const summary = item.card?.summary?.trim();
  const first = summary && sentence(summary);
  // A leading cost belongs in its own column. Keep the next sentence for
  // the description, including when the cost mentions extra memory.
  const description = summary && first && first === stated
    ? sentence(summary.slice(first.length + 1))
    : first;
  return {
    gives: item.gives ?? (item.card || use ? undefined : item.detail),
    cost: (stated && briefCost(stated, "completion")) ?? (field ? "\\( O(1) \\)" : undefined),
    field,
    gloss: item.card?.short ?? description,
    from: use,
    alias: item.alias && `${item.alias.lib} ${item.alias.name}`,
  };
}

const rows = new WeakMap<Completion, Row>();
/** Gives `option` its row. */
export const withRow = (option: Completion, r: Row) => (rows.set(option, r), option);

/** The cells after a row's name; every row has each, so the columns line up. */
export function columns(inline: (into: HTMLElement, text: string) => void) {
  const cell = (name: string, position: number, fill: (into: HTMLElement, r: Row) => void) => ({
    position,
    render: (option: Completion) => {
      const span = document.createElement("span");
      span.className = `cm-row-${name}`;
      const r = rows.get(option);
      if (r) fill(span, r);
      return span;
    },
  });
  return [
    // Whose name was typed sits by ours, and stays when a narrow editor drops the gloss.
    cell("alias", 55, (into, r) => {
      if (r.alias) into.textContent = r.alias;
    }),
    cell("gives", 60, (into, r) => {
      if (r.gives) into.textContent = r.gives;
    }),
    cell("cost", 70, (into, r) => {
      if (!r.cost) return;
      if (r.field) into.append("field · ");
      inline(into, r.cost);
    }),
    cell("gloss", 80, (into, r) => {
      if (r.gloss) inline(into, r.gloss);
      if (r.from) {
        const from = into.appendChild(document.createElement("span"));
        from.className = "cm-row-from";
        from.textContent = r.from;
      }
    }),
  ];
}

type Box = { left: number; right: number; top: number; bottom: number };
/**
 * Where the selected row's card goes: beside the list when there is room, else under or over
 * the whole list, never on its rows.
 */
export function beside(list: Box, option: Box, info: Box, space: Box) {
  const width = info.right - info.left;
  const height = info.bottom - info.top;
  const right = space.right - list.right;
  const left = list.left - space.left;
  if (width <= Math.max(left, right)) {
    const top = Math.max(space.top, Math.min(option.top, space.bottom - height)) - list.top;
    return { style: `top: ${top}px`, class: `cm-completionInfo-${width <= right ? "right" : "left"}` };
  }
  const under = space.bottom - list.bottom >= height || space.bottom - list.bottom > list.top - space.top;
  // The list can be narrower than the card and anchored near the right edge.
  const offset = Math.max(-left, Math.min(0, space.right - list.left - width));
  return { style: `${under ? "top" : "bottom"}: 100%; left: ${offset}px`, class: "cm-completionInfo-under" };
}
