import {
  acceptCompletion,
  autocompletion,
  closeCompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
  completionStatus,
  selectedCompletion,
  pickedCompletion,
  snippet,
  startCompletion,
} from "@codemirror/autocomplete";
import { isolateHistory } from "@codemirror/commands";
import {
  type Extension,
  Prec,
  StateEffect,
  StateField,
  Transaction,
} from "@codemirror/state";
import {
  closeHoverTooltips,
  Decoration,
  EditorView,
  hasHoverTooltips,
  hoverTooltip,
  keymap,
  showTooltip,
  type Tooltip,
  tooltips,
  type ViewUpdate,
  ViewPlugin,
} from "@codemirror/view";
import { compilerState, started } from "@/lib/cpl";
import { LspDoc, type Placed } from "@/lib/lsp";
import { plainMath } from "@/lib/plain-math";
import { highlightCode, tags } from "@lezer/highlight";
import { cpHighlight, cpLanguage } from "./cp-language";
import { beside, columns, row, withRow } from "./completion-row";
import { type Card, fit, hoverCard } from "./hover-card";
import { navigableCard } from "./card-navigation";
import { completeMethod } from "./method-completion";
import { parameterHints } from "./preferences";
import { lspActions } from "./lsp-actions";

type Position = { line: number; character: number };
type Range = { start: Position; end: Position };
type Location = { uri: string; range: Range };
type Markup = string | { kind?: string; value: string };
type Item = {
  label: string;
  kind?: number;
  detail?: string;
  documentation?: Markup;
  insertText?: string;
  insertTextFormat?: number;
  callEmpty?: boolean;
  textEdit?: { newText: string };
  /** The `use` line a name from outside the module's view brings with it. */
  additionalTextEdits?: { range: Range; newText: string }[];
  /** Beyond LSP: the type it gives, and its head and doc in parts (lsp.md §7). */
  gives?: string;
  /** The operator or foreign name the typed text matched. */
  alias?: { lib: string; name: string };
  card?: Card;
};

const kinds: Record<number, string> = {
  2: "method",
  3: "function",
  4: "function",
  5: "property",
  6: "variable",
  7: "class",
  8: "interface",
  9: "namespace",
  10: "property",
  13: "enum",
  14: "keyword",
  20: "enum",
  21: "constant",
  22: "class",
  25: "type",
};

const text = (m: Markup | Markup[] | undefined) =>
  (Array.isArray(m) ? m : m ? [m] : [])
    .map((x) => (typeof x === "string" ? x : x.value))
    .join("\n\n");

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
function inline(into: HTMLElement, line: string, entry?: (name: string) => string | undefined) {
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

function markdown(source: string): HTMLElement {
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
const stdNames = () => docLinks("names");

const stdTarget = (loc: Location | null) => {
  if (!loc) return null;
  const std = /\/std\/(?:(.+)\.cp)?$/.exec(loc.uri);
  return std ? { module: std[1]?.replace(/\//g, ".") ?? null, start: loc.range.start } : null;
};

// Several fields can share one declaration line. Never guess a nearby item.
async function stdPage({ module, start }: { module: string | null; start: Position }) {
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

function editorCard(card: Card, page: string | undefined, known: Record<string, string>, own?: string) {
  const root = hoverCard(card, page, cardTools(card, known, own, page));
  return navigableCard(root, async (module, anchor) => {
    const cards = await docCards(`cards/${module}`);
    return Object.hasOwn(cards, anchor) ? cards[anchor] : undefined;
  }, (next, url) => hoverCard(next, url, cardTools(next, known, undefined, url)));
}

type SignatureHelp = {
  signatures: {
    label: string;
    parameters?: { label: string | [number, number] }[];
    activeParameter?: number;
  }[];
  activeSignature?: number;
  activeParameter?: number;
};

const setInspection = StateEffect.define<Tooltip | null>();
const inspection = StateField.define<Tooltip | null>({
  create: () => null,
  update(tip, tr) {
    for (const e of tr.effects) if (e.is(setInspection)) return e.value;
    return tr.docChanged || tr.selection ? null : tip;
  },
  provide: (f) => showTooltip.from(f),
});

const setSignature = StateEffect.define<Tooltip | null>();
const signatureField = StateField.define<Tooltip | null>({
  create: () => null,
  update(tip, tr) {
    for (const e of tr.effects) if (e.is(setSignature)) return e.value;
    if (tr.docChanged || tr.selection || tr.startState.facet(parameterHints) !== tr.state.facet(parameterHints)) return null;
    return tip;
  },
  provide: (f) => showTooltip.from(f),
});

function signatureTip(help: SignatureHelp, pos: number, name?: string): Tooltip | null {
  const sig = help.signatures[help.activeSignature ?? 0];
  if (!sig?.parameters?.length) return null;
  const active = sig.activeParameter ?? help.activeParameter ?? (name ? undefined : 0);
  const param = active === undefined ? undefined : sig.parameters[active]?.label;
  const [from, to] =
    typeof param === "string"
      ? [sig.label.indexOf(param), sig.label.indexOf(param) + param.length]
      : (param ?? [-1, -1]);
  // A colon can also introduce a type inside a lambda or a record field.
  const parameter = sig.label.slice(from, to);
  if (name && parameter.match(/(\w+)\s*:/)?.[1] !== name) return null;
  return {
    pos,
    above: !name,
    strictSide: !!name,
    create() {
      const dom = document.createElement("div");
      dom.className = "cm-lsp-doc cm-signature-help";
      if (from < 0) dom.textContent = sig.label;
      else {
        const b = document.createElement("b");
        b.textContent = parameter;
        dom.append(sig.label.slice(0, from), b, sig.label.slice(to));
      }
      return { dom, offset: { x: 0, y: name ? 5 : 0 } };
    },
  };
}

/**
 * Hover, completion and go to definition (Ctrl/Cmd-click or F12) from the
 * language server, the same answers Neovim, VS Code and JetBrains get.
 * `prefix` is code sent ahead of the editor's text, as the checker gets it.
 */
export function intelligence(
  prefix: string,
  editable: boolean,
  diagnostics: { show: (view: EditorView, placed: Placed[], head: number) => void; onLoad: boolean } | null = null,
): Extension {
  const head = prefix ? `${prefix}\n` : "";
  const above = head.split("\n").length - 1;
  const server = ViewPlugin.fromClass(
    class {
      doc: LspDoc;
      constructor(view: EditorView) {
        const show = diagnostics && ((placed: Placed[]) =>
          diagnostics.show(view, actions.fixes(view, placed), head.length));
        this.doc = new LspDoc(() => head + view.state.doc.toString(), show ?? undefined);
        // Showing code costs no wasm: its diagnostics wait for focus, an edit, a run, or `onLoad`.
        if (diagnostics) this.doc.sync(diagnostics.onLoad);
      }
      update(u: ViewUpdate) {
        if (!diagnostics) return;
        // Focus is the intent to edit: the compiler loads and checks before the first keystroke.
        if (u.focusChanged && u.view.hasFocus) this.doc.sync();
        if (!u.docChanged) return;
        const typed = u.transactions.some((tr) => tr.annotation(Transaction.userEvent) !== undefined);
        this.doc.sync(typed);
      }
      destroy() {
        this.doc.close();
      }
    },
  );
  const toLsp = (view: EditorView, pos: number): Position => {
    const line = view.state.doc.lineAt(pos);
    return { line: line.number - 1 + above, character: pos - line.from };
  };
  const fromLsp = (view: EditorView, p: Position): number | null => {
    const n = p.line - above + 1;
    if (n < 1 || n > view.state.doc.lines) return null;
    const line = view.state.doc.line(n);
    return Math.min(line.from + p.character, line.to);
  };
  // A std item's docs come with its completion item, resolved when it shows its info.
  // The selected row's card is the hover card: one design for a name, wherever it is met.
  const rowCard = async (item: Item) => {
    const known = await stdNames();
    // Only a name a module declares has one entry; a member's name may be many types'.
    const member = item.kind === 2 || item.kind === 5;
    return editorCard(item.card!, member ? undefined : known[item.label], known, item.label);
  };
  const ask = <T>(
    view: EditorView,
    method: string,
    pos: number,
    extra: object = {},
  ) =>
    view
      .plugin(server)!
      .doc.request<T>(method, { position: toLsp(view, pos), ...extra })
      .catch(() => null);
  // The compiler is a ~1.9 MB download: hovering only loads it once the
  // reader is working in this editor.
  const wanted = (view: EditorView) => started() || view.hasFocus;

  let hoverDismissed = false;
  async function definitionAt(view: EditorView, pos: number) {
    const def = await ask<Location | Location[]>(view, "textDocument/definition", pos);
    return Array.isArray(def) ? def[0] : def;
  }
  async function documentation(view: EditorView, pos: number) {
    const doc = view.state.doc;
    const [h, def] = await Promise.all([
      ask<{ range?: Range; card?: Card }>(
        view,
        "textDocument/hover",
        pos,
      ),
      definitionAt(view, pos),
    ]);
    const std = stdTarget(def);
    if (!h?.card) return null;
    const [page, known] = await Promise.all([std && stdPage(std), stdNames()]);
    if (view.state.doc !== doc) return null;
    const from = (h.range && fromLsp(view, h.range.start)) ?? pos;
    const to = (h.range && fromLsp(view, h.range.end)) ?? pos;
    const card = h.card;
    // A card never links its own name to itself.
    const own = card.title.match(/^(?:pub\s+)?(?:fn|struct|enum|trait|type|domain)\s+(?:\w+\.)?(\w+)/)?.[1];
    return {
      pos: from,
      end: to,
      title: card.title,
      dom: editorCard(card, page ?? undefined, known, own),
    };
  }
  const hover = hoverTooltip(
    async (view, pos) => {
      if (hoverDismissed || !wanted(view) || view.state.field(inspection)) return null;
      const result = await documentation(view, pos);
      if (!result || hoverDismissed || view.state.field(inspection)) return null;
      const { dom } = result;
      return {
        pos: result.pos,
        end: result.end,
        create: () => ({ dom, positioned: (space) => fit(dom, space) }),
      };
    },
    { hideOnChange: true },
  );

  // A keyboard lookup belongs to the caret, independent of pointer motion.
  // Mount before asking so Escape and focus changes cancel even a cold lookup.
  function inspect(view: EditorView) {
    dismiss(view);
    const pos = view.state.selection.main.head;
    const tip: Tooltip = {
      pos,
      create() {
        const dom = document.createElement("div");
        dom.className = "cm-inspection";
        dom.tabIndex = -1;
        dom.setAttribute("role", "dialog");
        dom.setAttribute("aria-label", "Documentation");
        const status = dom.appendChild(document.createElement("div"));
        status.className = "cm-lsp-doc";
        status.setAttribute("role", "status");
        status.textContent = "Loading documentation…";
        dom.onkeydown = (e) => {
          // The tooltip sits at the end of the document, outside the editor's tab order.
          if (e.key === "Tab" && e.target === dom && !e.shiftKey) {
            const first = dom.querySelector<HTMLElement>("a, summary, button");
            if (first) {
              e.preventDefault();
              first.focus();
            }
            return;
          }
          if (e.key !== "Escape") return;
          e.preventDefault();
          view.focus();
          dismiss(view);
        };
        dom.addEventListener("focusout", () => queueMicrotask(() => {
          if (dom.isConnected && !dom.contains(dom.ownerDocument.activeElement))
            view.dispatch({ effects: setInspection.of(null) });
        }));
        return {
          dom,
          mount() {
            queueMicrotask(async () => {
              if (!dom.isConnected) return;
              dom.focus({ preventScroll: true });
              const result = await documentation(view, pos);
              if (!dom.isConnected) return;
              if (!result) {
                status.textContent = "No documentation here. Esc to return to code.";
                return;
              }
              dom.replaceChildren(result.dom);
              dom.setAttribute("aria-label", result.title);
              view.requestMeasure();
            });
          },
          positioned(space) {
            const card = dom.querySelector<HTMLElement>(".cm-hover-card");
            if (card) fit(card, space);
          },
        };
      },
    };
    view.dispatch({ effects: setInspection.of(tip) });
    return true;
  }

  let reopened = false;
  const note = (from: number, label: string): CompletionResult => ({
    from,
    filter: false,
    options: [{ label, type: "text", apply: () => {} }],
  });

  function insertion(item: Item): Completion["apply"] {
    const name = item.textEdit?.newText ?? item.insertText ?? item.label;
    const { additionalTextEdits, callEmpty } = item;
    const expand = item.insertTextFormat === 2 ? snippet(name.replace(/\$(\d+)/g, "${$1}")) : null;
    if (additionalTextEdits?.length) {
      return (view, option, from, to) => {
        const extra = view.state.changes(additionalTextEdits.flatMap((e) => {
          const start = fromLsp(view, e.range.start);
          const end = fromLsp(view, e.range.end);
          return start === null || end === null ? [] : [{ from: start, to: end, insert: e.newText }];
        }));
        const a = extra.mapPos(from, 1), b = extra.mapPos(to, 1);
        if (expand) {
          view.dispatch({ changes: extra, userEvent: "input.complete" });
          return expand(view, option, a, b);
        }
        view.dispatch({ changes: extra }, {
          sequential: true,
          changes: { from: a, to: b, insert: name },
          selection: { anchor: a + name.length },
          annotations: [pickedCompletion.of(option), isolateHistory.of("full")],
          userEvent: "input.complete",
          scrollIntoView: true,
        });
      };
    }
    if (expand) return expand;
    if (callEmpty === undefined) return name;
    return (view, option, from, to) =>
      view.dispatch(completeMethod(view.state, option, from, to, name, callEmpty));
  }

  async function complete(
    ctx: CompletionContext,
  ): Promise<CompletionResult | null> {
    const word = ctx.matchBefore(/\w*/)!;
    const dot = ctx.state.sliceDoc(word.from - 1, word.from) === ".";
    // `(` and `,` open the call's argument names, `{` a `use`'s items.
    const opener =
      word.from === word.to && !ctx.explicit
        ? ctx.matchBefore(/[(,{] ?$/)
        : null;
    if (!ctx.view || (!ctx.explicit && !dot && !opener && word.from === word.to))
      return null;
    const context =
      dot && word.from === word.to
        ? { triggerKind: 2, triggerCharacter: "." }
        : opener
          ? { triggerKind: 2, triggerCharacter: opener.text[0] }
          : { triggerKind: 1 };
    // Until cpl.wasm answers, the menu says it is loading or didn't load, and
    // opens again with the real items once the request settles (complete/U30).
    const view = ctx.view;
    const state = compilerState();
    if (state === "failed" && reopened) {
      reopened = false;
      return note(word.from, "The compiler didn't load, so there are no suggestions. Press Ctrl+Space to try again.");
    }
    reopened = false;
    const pending = ask<{ items: Item[] } | Item[]>(
      view,
      "textDocument/completion",
      ctx.pos,
      { context },
    );
    if (state !== "ready") {
      // Reopened once the compiler answers or fails to load, which the menu then says.
      void pending.catch(() => null).then(() => {
        if (completionStatus(view.state) !== "active") return;
        reopened = true;
        startCompletion(view);
      });
      return note(word.from, "Loading the compiler for suggestions…");
    }
    const res = await pending;
    if (!res || ctx.aborted) return null;
    const items = Array.isArray(res) ? res : res.items;
    const options = items.map(
      (it): Completion => {
        const doc = text(it.documentation);
        return withRow({
          label: it.label,
          type: kinds[it.kind ?? 0],
          apply: insertion(it),
          info: it.card
            ? () => rowCard(it)
            : doc
              ? () => markdown(doc)
              : undefined,
        }, row(it));
      },
    );
    // The compiler ranks by scope, expected type, aliases and subsequence.
    // CodeMirror's second filter drops valid matches (e.g. X → yx), and a
    // cached list misses aliases that appear as the user keeps typing.
    const prefix = word.text.toLowerCase();
    return {
      from: word.from,
      options,
      filter: false,
      // A resolved method is no longer a member hole, so asking again
      // would close the menu just as Enter should insert its arguments.
      update(result, from, to, ctx) {
        if (!dot) return null;
        const typed = ctx.state.sliceDoc(from, to);
        if (typed.length <= word.text.length || !typed.startsWith(word.text)) return null;
        if (!items.some(it => it.label === typed && it.callEmpty !== undefined)) return null;
        return {
          ...result,
          from,
          to,
          options: options.filter(option => option.label.startsWith(typed)),
          getMatch: () => [0, typed.length],
        };
      },
      getMatch({ label }) {
        const name = label.toLowerCase();
        const ranges: number[] = [];
        let start = 0;
        for (const letter of prefix) {
          const at = name.indexOf(letter, start);
          if (at < 0) return [];
          start = at + letter.length;
          if (ranges.at(-1) === at) ranges[ranges.length - 1] = start;
          else ranges.push(at, start);
        }
        return ranges;
      },
    };
  }

  async function definition(view: EditorView, pos: number) {
    const doc = view.state.doc;
    const target = view.plugin(links)?.target;
    const loc = await (target && target.from <= pos && pos < target.to
      ? target.location
      : definitionAt(view, pos));
    if (loc && view.state.doc === doc && view.plugin(server)) await go(view, loc);
  }

  function characterAt(view: EditorView, pointer: { x: number; y: number }) {
    const hit = view.posAndSideAtCoords(pointer);
    return hit && hit.pos + (hit.assoc < 0 ? -1 : 0);
  }

  // Only the editor under the mouse tracks modifier changes. A stationary
  // pointer also works when the user presses Cmd after finding the name.
  const linkMark = Decoration.mark({ class: "cm-definition-link" });
  const setLink = StateEffect.define<{ from: number; to: number } | null>();
  const links = ViewPlugin.fromClass(class {
    pointer: { x: number; y: number } | null = null;
    target: { from: number; to: number; location: ReturnType<typeof definitionAt> } | null = null;
    marks = Decoration.none;
    constructor(readonly view: EditorView) {}
    update(u: ViewUpdate) {
      if (u.docChanged || u.selectionSet) {
        this.target = null;
        this.marks = Decoration.none;
      }
      for (const tr of u.transactions) for (const e of tr.effects) {
        if (e.is(setLink)) this.marks = e.value
          ? Decoration.set([linkMark.range(e.value.from, e.value.to)])
          : Decoration.none;
      }
    }
    key = (e: KeyboardEvent) => {
      if (e.key === "Control" || e.key === "Meta") this.preview(e.ctrlKey || e.metaKey);
    };
    preview(active: boolean) {
      const view = this.view;
      if (active) {
        hoverDismissed = true;
        if (hasHoverTooltips(view.state)) view.dispatch({ effects: closeHoverTooltips });
      }
      const pos = active && this.pointer ? characterAt(view, this.pointer) ?? -1 : -1;
      const word = pos >= 0 ? view.state.wordAt(pos) : null;
      const next = word && pos < word.to ? word : null;
      if (next?.from === this.target?.from) return;
      this.target = null;
      if (this.marks.size) view.dispatch({ effects: setLink.of(null) });
      if (!next) return;
      const location = definitionAt(view, next.from);
      this.target = { from: next.from, to: next.to, location };
      void location.then((loc) => {
        if (!loc || this.target?.location !== location) return;
        const local = loc.uri === view.plugin(server)!.doc.uri && fromLsp(view, loc.range.start) !== null;
        if (local || stdTarget(loc)) view.dispatch({ effects: setLink.of(next) });
      });
    }
    leave = () => {
      this.preview(false);
      this.destroy();
    };
    destroy() {
      this.pointer = this.target = null;
      window.removeEventListener("keydown", this.key);
      window.removeEventListener("keyup", this.key);
      window.removeEventListener("blur", this.leave);
    }
  }, {
    decorations: (p) => p.marks,
    eventObservers: {
      mousemove(e) {
        if (!this.pointer) {
          window.addEventListener("keydown", this.key);
          window.addEventListener("keyup", this.key);
          window.addEventListener("blur", this.leave);
        }
        this.pointer = { x: e.clientX, y: e.clientY };
        hoverDismissed = false;
        this.preview(e.ctrlKey || e.metaKey);
      },
      mouseleave() { this.leave(); },
      scroll() { this.leave(); },
    },
  });

  // Shows `loc`: a place in this editor, or the docs page of a std item or of std itself.
  async function go(view: EditorView, loc: Location) {
    if (loc.uri === view.plugin(server)!.doc.uri) {
      const from = fromLsp(view, loc.range.start);
      if (from === null) return;
      view.dispatch({
        selection: { anchor: from, head: fromLsp(view, loc.range.end) ?? from },
        scrollIntoView: true,
      });
      view.focus();
      return;
    }
    const std = stdTarget(loc);
    if (!std) return;
    window.open(await stdPage(std), "_blank", "noopener");
  }

  const actions = lspActions({
    editable,
    uri: (view) => view.plugin(server)!.doc.uri,
    request: <T,>(view: EditorView, method: string, params: object = {}) =>
      view.plugin(server)!.doc.request<T>(method, params).catch(() => null),
    toLsp,
    fromLsp,
    wanted,
    go,
  });

  // Request automatic help only at the start of an argument on this line.
  // The server decides whether this is a call and which parameter applies.
  const signature = ViewPlugin.fromClass(
    class {
      timer = 0;
      asked = 0;
      constructor(readonly view: EditorView) {}
      cancel() {
        clearTimeout(this.timer);
        ++this.asked;
      }
      update(u: ViewUpdate) {
        const enabled = u.state.facet(parameterHints);
        if (!(u.docChanged || u.selectionSet || u.focusChanged || enabled !== u.startState.facet(parameterHints))) return;
        this.cancel();
        if (!enabled || !u.view.hasFocus || !(u.docChanged || u.selectionSet)) return;
        const { doc, selection } = u.state;
        const { head, empty } = selection.main;
        if (!empty || selection.ranges.length !== 1) return;
        const line = doc.lineAt(head);
        const before = line.text.slice(0, head - line.from);
        const name = before.match(/(?:^|[(,])\s*([a-zA-Z_]\w*)\s*:\s*$/)?.[1];
        if (!name && !/[(,]\s*$/.test(before)) return;
        this.timer = window.setTimeout(() => void this.refresh(name), 150);
      }
      async refresh(name?: string) {
        const view = this.view;
        this.cancel();
        const request = this.asked;
        const pos = view.state.selection.main.head;
        const help = await ask<SignatureHelp>(view, "textDocument/signatureHelp", pos);
        if (request !== this.asked || !view.hasFocus) return;
        const tip = help && signatureTip(help, pos, name);
        if (tip) view.dispatch({ effects: setSignature.of(tip) });
      }
      destroy() {
        this.cancel();
      }
    },
  );

  function dismiss(view: EditorView) {
    hoverDismissed = true;
    view.plugin(signature)?.cancel();
    const open = hasHoverTooltips(view.state) || view.state.field(signatureField, false) || view.state.field(inspection);
    if (open) view.dispatch({ effects: [closeHoverTooltips, setSignature.of(null), setInspection.of(null)] });
    return closeCompletion(view) || !!open;
  }

  // Hover links and diagnostic buttons are mounted under body, outside the
  // editor keymap. Listen there only while this editor has a hover open.
  const hoverKeys = ViewPlugin.fromClass(class {
    constructor(readonly view: EditorView) {}
    key = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      const inside = event.target instanceof Element && event.target.closest(".cm-tooltip-hover");
      if (!inside && event.target !== this.view.dom.ownerDocument.body) return;
      dismiss(this.view);
      if (inside) {
        event.preventDefault();
        this.view.focus();
      }
    };
    update(u: ViewUpdate) {
      // hideOnChange closes visible cards, but not a pending hover timer.
      if (u.docChanged || u.selectionSet) hoverDismissed = true;
      if (hasHoverTooltips(u.startState) === hasHoverTooltips(u.state)) return;
      if (hasHoverTooltips(u.state)) this.view.dom.ownerDocument.addEventListener("keydown", this.key);
      else this.detach();
    }
    detach() { this.view.dom.ownerDocument.removeEventListener("keydown", this.key); }
    destroy() { this.detach(); }
  });

  return [
    // In the page body, so an editor that scrolls its own content can't clip them.
    tooltips({
      parent: document.body,
      tooltipSpace(view) {
        const doc = view.dom.ownerDocument;
        const { clientHeight: bottom, clientWidth: right } = doc.documentElement;
        let top = 0;
        if (!view.dom.closest('[data-expanded=true]')) {
          for (const nav of doc.querySelectorAll('#nd-nav, #nd-subnav')) {
            top = Math.max(top, nav.getBoundingClientRect().bottom);
          }
        }
        return { left: 0, right, top, bottom };
      },
    }),
    server,
    hover,
    inspection,
    keymap.of([{ key: "Shift-F1", run: inspect }]),
    hoverKeys,
    Prec.highest(keymap.of([{ key: "Escape", run: dismiss }])),
    links,
    // CodeMirror installs its own Enter binding at highest precedence too.
    editable ? Prec.highest(keymap.of([
      { key: "Tab", run: acceptCompletion },
      { key: "Enter", run(view) {
        // Let the normal Enter binding run when accepting would change nothing.
        // Imports, snippets and method calls have function-valued apply handlers.
        const selected = selectedCompletion(view.state);
        const { head, empty } = view.state.selection.main;
        if (empty && typeof selected?.apply === "string") {
          const line = view.state.doc.lineAt(head);
          const word = line.text.slice(0, head - line.from).match(/\w+$/)?.[0];
          if (word === selected.apply) closeCompletion(view);
        }
        return false;
      } },
    ])) : [],
    editable ? autocompletion({
      override: [complete],
      addToOptions: columns(inline),
      positionInfo: (_view, list, option, info, space) => beside(list, option, info, space),
    }) : [],
    editable ? [
      signatureField,
      signature,
      EditorView.focusChangeEffect.of((_, focused) => focused ? null : setSignature.of(null)),
      Prec.highest(keymap.of([{
        key: "Ctrl-Shift-Space",
        run: (view) => {
          void view.plugin(signature)?.refresh();
          return true;
        },
      }])),
    ] : [],
    actions.extension,
    keymap.of([
      {
        key: "F12",
        run: (view) => (
          void definition(view, view.state.selection.main.head),
          true
        ),
      },
    ]),
    EditorView.domEventHandlers({
      mousedown(event, view) {
        if (event.button !== 0 || !(event.ctrlKey || event.metaKey))
          return false;
        const pos = characterAt(view, { x: event.clientX, y: event.clientY });
        if (pos === null || pos < 0) return false;
        event.preventDefault();
        void definition(view, pos);
        return true;
      },
    }),
    EditorView.theme({
      ".cm-definition-link": { cursor: "pointer", textDecoration: "underline", textUnderlineOffset: "0.18em" },
      // CodeMirror's body portal must clear the expanded workspace (45)
      // but stay behind settings and other dialogs (50).
      "&:has(.cm-tooltip)": { zIndex: 46 },
      ".cm-tooltip": {
        backgroundColor: "var(--popover)",
        color: "var(--popover-foreground)",
        border: "1px solid var(--border)",
        borderRadius: "6px",
        fontSize: "12px",
      },
      ".cm-lsp-doc": {
        maxWidth: "min(32rem, 90vw)",
        maxHeight: "18rem",
        overflow: "auto",
        padding: "6px 10px",
      },
      ".cm-lsp-doc pre": {
        fontFamily: "var(--font-mono)",
        whiteSpace: "pre-wrap",
        margin: "2px 0",
      },
      ".cm-lsp-doc p": { margin: "6px 0" },
      // One scroll area, even when a long signature fills the card. Docs stays in reach.
      ".cm-hover-card": {
        display: "flex",
        flexDirection: "column",
        width: "max-content",
        minWidth: "min(22rem, 90vw)",
        maxWidth: "min(40rem, 90vw)",
        padding: "0",
        overflow: "hidden",
        fontFamily: "var(--font-sans)",
        fontSize: "12.5px",
        lineHeight: "1.5",
      },
      ".cm-hover-card code, .cm-hover-card pre": { fontFamily: "var(--font-mono)", fontSize: "12px" },
      ".cm-card-content": { overflowY: "auto", overscrollBehavior: "contain" },
      ".cm-card-head": { padding: "8px 12px", borderBottom: "1px solid var(--border)" },
      ".cm-card-head:last-child": { borderBottom: "none" },
      ".cm-card-title": { whiteSpace: "pre-wrap", overflowWrap: "anywhere", margin: "0" },
      ".cm-card-here": { whiteSpace: "pre-wrap", overflowWrap: "anywhere", margin: "2px 0 0", opacity: "0.85" },
      ".cm-card-summary": { margin: "6px 0 0" },
      ".cm-card-body": { padding: "2px 12px 8px", overflowWrap: "anywhere" },
      ".cm-card-section": { marginTop: "10px" },
      ".cm-card-label": {
        margin: "0 0 3px",
        color: "var(--muted-foreground)",
        fontSize: "10.5px",
        fontWeight: "600",
        letterSpacing: "0.06em",
        textTransform: "uppercase",
      },
      ".cm-card-rows": {
        display: "grid",
        gridTemplateColumns: "max-content minmax(0, 1fr)",
        columnGap: "12px",
        rowGap: "3px",
        margin: "0",
      },
      ".cm-card-rows dt": { whiteSpace: "nowrap" },
      ".cm-card-rows dd": { margin: "0" },
      ".cm-card-owner": { marginBottom: "4px", overflowWrap: "anywhere" },
      ".cm-card-fields": { margin: "0" },
      ".cm-card-fields dt": {
        display: "flex", alignItems: "baseline", flexWrap: "wrap", gap: "2px 10px",
        borderTop: "1px solid var(--border)", paddingTop: "6px",
      },
      ".cm-card-fields dd": { margin: "2px 0 6px" },
      ".cm-card-cost": { marginLeft: "auto", color: "var(--muted-foreground)" },
      ".cm-card-field-type": { color: "var(--muted-foreground)", overflowWrap: "anywhere" },
      ".cm-card-access": {
        display: "inline-block", marginLeft: "auto", fontSize: "11px",
        whiteSpace: "nowrap", backgroundColor: "var(--muted)", padding: "1px 6px", borderRadius: "4px",
      },
      ".cm-card-examples summary": { cursor: "pointer", color: "var(--muted-foreground)", padding: "3px 0" },
      ".cm-card-facts dt": { margin: "0", lineHeight: "1.9" },
      ".cm-card-facts .cm-card-example": { margin: "0" },
      ".cm-card-default, .cm-card-why": { color: "var(--muted-foreground)" },
      ".cm-card-example": {
        whiteSpace: "pre",
        overflowX: "auto",
        margin: "0 0 4px",
        padding: "6px 8px",
        borderRadius: "4px",
        backgroundColor: "var(--muted)",
      },
      ".cm-card-related": { display: "flex", flexWrap: "wrap", gap: "2px 14px", margin: "0", padding: "0", listStyle: "none" },
      ".cm-card-why": { marginLeft: "5px" },
      ".cm-hover-card a": { textDecoration: "underline dotted", textUnderlineOffset: "3px" },
      ".cm-hover-card a:hover": { textDecoration: "underline" },
      ".cm-card-foot": {
        display: "flex",
        gap: "14px",
        padding: "5px 12px",
        borderTop: "1px solid var(--border)",
        color: "var(--muted-foreground)",
      },
      ".cm-card-foot a": { textDecoration: "none" },
      ".cm-card-back, .cm-card-status": {
        padding: "5px 12px", textAlign: "left", color: "var(--muted-foreground)",
        borderBottom: "1px solid var(--border)", flexShrink: "0",
      },
      ".cm-card-back": { cursor: "pointer" },
      ".cm-card-back:hover": { backgroundColor: "var(--accent)", color: "var(--accent-foreground)" },
      ".cm-card-back:focus-visible": { outlineOffset: "-2px" },
      ".cm-lsp-doc code": { fontFamily: "var(--font-mono)" },
      ".cm-lsp-doc a": { textDecoration: "underline" },
      // Rows share their columns: name, the type it gives, cost, gloss.
      ".cm-tooltip-autocomplete > ul": {
        display: "grid",
        gridTemplateColumns: "auto auto auto minmax(0, auto) auto minmax(0, 22rem)",
        maxWidth: "min(54rem, 94vw)",
        fontFamily: "var(--font-mono)",
        maxHeight: "14rem",
      },
      ".cm-tooltip-autocomplete > ul > li": {
        display: "grid",
        gridTemplateColumns: "subgrid",
        gridColumn: "1 / -1",
        alignItems: "center",
        columnGap: "14px",
        padding: "3px 10px 3px 6px",
        lineHeight: "1.5",
      },
      ".cm-tooltip-autocomplete > ul > li > .cm-completionIcon": { padding: "0", width: "1em" },
      ".cm-row-alias, .cm-row-gives, .cm-row-cost, .cm-row-gloss": {
        overflow: "hidden",
        textOverflow: "ellipsis",
        whiteSpace: "nowrap",
        color: "var(--muted-foreground)",
      },
      ".cm-row-gives": { maxWidth: "16rem" },
      // A prose cost can span lines, but keep each formula together.
      ".cm-row-cost": { fontFamily: "var(--font-sans)", maxWidth: "16rem", whiteSpace: "normal" },
      ".cm-row-cost .katex": { fontSize: "1.18em", whiteSpace: "nowrap" },
      ".cm-row-gloss": { fontFamily: "var(--font-sans)" },
      ".cm-row-gloss code": { fontFamily: "var(--font-mono)" },
      ".cm-row-gloss a": { color: "inherit", textDecoration: "none", pointerEvents: "none" },
      ".cm-row-alias:not(:empty)": {
        fontSize: "0.85em",
        alignSelf: "center",
        padding: "0 0.4em",
        marginLeft: "0.8em",
        border: "1px solid var(--border)",
        borderRadius: "4px",
        whiteSpace: "nowrap",
      },
      ".cm-row-from": { fontFamily: "var(--font-mono)", opacity: "0.8" },
      ".cm-row-gloss:not(:empty) > .cm-row-from:not(:first-child)": { marginLeft: "0.8em" },
      "li[aria-selected] > .cm-row-alias, li[aria-selected] > .cm-row-gives, li[aria-selected] > .cm-row-cost, li[aria-selected] > .cm-row-gloss": {
        color: "inherit",
      },
      // A narrow editor drops the gloss first; the type and the cost stay.
      "@media (max-width: 640px)": {
        ".cm-row-gloss, .cm-tooltip-autocomplete > ul > li > .cm-completionIcon": { display: "none" },
        ".cm-tooltip-autocomplete > ul": {
          width: "min(26rem, 94vw)",
          gridTemplateColumns: "fit-content(34%) fit-content(28%) minmax(0, 1fr) fit-content(40%)",
        },
        ".cm-tooltip-autocomplete > ul > li": { columnGap: "6px" },
        ".cm-tooltip-autocomplete .cm-completionLabel": { overflow: "hidden", textOverflow: "ellipsis" },
        ".cm-row-alias:not(:empty)": { marginLeft: "0" },
      },
      ".cm-tooltip.cm-completionInfo": { padding: "0", maxWidth: "none" },
      ".cm-completionInfo.cm-completionInfo-under": { margin: "2px 0" },
      ".cm-completionInfo > .cm-hover-card": { maxHeight: "min(60vh, 26rem)", minWidth: "min(18rem, 90vw)", maxWidth: "min(30rem, 90vw)" },
      ".cm-tooltip-autocomplete > ul > li[aria-selected]": {
        backgroundColor: "var(--accent)",
        color: "var(--accent-foreground)",
      },
      ".cm-completionDetail": {
        color: "var(--muted-foreground)",
        marginLeft: "1em",
        fontStyle: "normal",
      },
    }),
  ];
}
