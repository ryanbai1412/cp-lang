import { closeCompletion } from "@codemirror/autocomplete";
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
import { started } from "@/lib/cpl";
import { LspDoc, type Placed } from "@/lib/lsp";
import { type Card, fit } from "./hover-card";
import { editorCard, stdNames, stdPage, stdTarget } from "./documentation";
import { completions } from "./completions";
import { intelligenceTheme } from "./intelligence-theme";
import type { Location, Position, Range } from "./lsp-types";
import { parameterHints } from "./preferences";
import { lspActions } from "./lsp-actions";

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
    editable ? completions(ask, fromLsp) : [],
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
    intelligenceTheme,
  ];
}
