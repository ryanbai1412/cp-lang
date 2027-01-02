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
import { Prec, type Extension } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { compilerState } from "@/lib/cpl";
import { beside, columns, row, withRow } from "./completion-row";
import { editorCard, inline, markdown, stdNames } from "./documentation";
import type { Card } from "./hover-card";
import type { AskAt, Lsp, TextEdit } from "./lsp-types";
import { completeMethod } from "./method-completion";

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
  additionalTextEdits?: TextEdit[];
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

export function completions(ask: AskAt, fromLsp: Lsp["fromLsp"]): Extension {
  // A std item's docs come with its completion item, resolved when it shows its info.
  // The selected row's card is the hover card: one design for a name, wherever it is met.
  const rowCard = async (item: Item) => {
    const known = await stdNames();
    // Only a name a module declares has one entry; a member's name may be many types'.
    const member = item.kind === 2 || item.kind === 5;
    return editorCard(item.card!, member ? undefined : known[item.label], known, item.label);
  };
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

  return [
    // CodeMirror installs its own Enter binding at highest precedence too.
    Prec.highest(keymap.of([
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
    ])),
    autocompletion({
      override: [complete],
      addToOptions: columns(inline),
      positionInfo: (_view, list, option, info, space) => beside(list, option, info, space),
    }),
  ];
}
