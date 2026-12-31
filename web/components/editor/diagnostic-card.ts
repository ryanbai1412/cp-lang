// A diagnostic as the editor shows it on hover: what is wrong, each fix as a
// row that says what it writes and when to pick it, and the code's page
// (handbook/design/ux/editor-diagnostics.md).

import type { LspDiagnostic } from "@/lib/cpl";
import type { QuickFix } from "@/lib/lsp";

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, className: string, parent: HTMLElement) => {
  const e = parent.appendChild(document.createElement(tag));
  e.className = className;
  return e;
};

/** Message text into `into`, each `code span` as code. */
function inline(into: HTMLElement, text: string) {
  for (const part of text.split(/(`[^`]+`)/)) {
    if (part.length > 2 && part.startsWith("`")) into.appendChild(document.createElement("code")).textContent = part.slice(1, -1);
    else if (part) into.appendChild(document.createTextNode(part));
  }
}

export function diagnosticCard({ message, code, details }: LspDiagnostic, pending?: Promise<QuickFix[]>): HTMLElement {
  const card = document.createElement("div");
  card.className = "cm-diag-card";
  const head = el("div", "cm-diag-said", card);
  inline(head, details?.headline ?? message);
  function line(label: string, text: string) {
    const row = el("div", "cm-diag-line", card);
    el("span", "cm-diag-label", row).textContent = label;
    inline(el("span", "", row), text);
    return row;
  }
  for (const note of details?.notes ?? []) line("note", note);
  const help = details?.help && line("help", details.help);
  const why = /^[EWR]\d{4}$/.test(code) ? el("a", "cm-diag-why", card) : null;
  if (why) {
    why.href = `/errors/${code}`;
    why.target = "_blank";
    why.rel = "noopener";
    why.textContent = `Why? ${code}`;
  }
  // Republishing diagnostics closes CodeMirror's hover. Add the late rows to
  // this card only, preserving keyboard focus on the explanation link.
  void pending?.then((fixes) => {
    if (!fixes.length) return;
    if (help && details.helpIsFix) help.remove();
    const list = el("div", "cm-diag-fixes", card);
    card.insertBefore(list, why);
    el("span", "cm-diag-label", list).textContent = "fix";
    for (const fix of fixes) {
      const button = el("button", "cm-diagnosticAction cm-diag-fix", list);
      button.type = "button";
      if (fix.preview) {
        const { code, when } = fix.preview;
        el("code", "", button).textContent = code;
        if (when) inline(el("span", "cm-diag-when", button), when);
      } else inline(button, fix.title);
      button.onclick = fix.apply;
    }
  });
  return card;
}

/** The card's look, in the editor's own tokens. */
export const diagnosticCardTheme = {
  ".cm-tooltip-lint": { maxWidth: "min(40rem, 92vw)" },
  ".cm-diagnostic": { padding: "8px 12px" },
  ".cm-diag-card": {
    display: "grid",
    rowGap: "6px",
    fontFamily: "var(--font-sans)",
    fontSize: "12.5px",
    lineHeight: "1.5",
    whiteSpace: "normal",
  },
  ".cm-diag-card code": {
    fontFamily: "var(--font-mono)",
    fontSize: "12px",
    padding: "0 3px",
    borderRadius: "3px",
    backgroundColor: "var(--muted)",
  },
  ".cm-diag-said": { fontWeight: "500" },
  ".cm-diag-line": { display: "grid", gridTemplateColumns: "2.5rem 1fr", color: "var(--muted-foreground)" },
  ".cm-diag-label": { color: "var(--muted-foreground)", fontSize: "11px", lineHeight: "19px" },
  ".cm-diag-fixes": { display: "grid", gridTemplateColumns: "2.5rem 1fr", rowGap: "4px", alignItems: "baseline" },
  ".cm-diag-fix": {
    gridColumn: "2",
    display: "flex",
    flexWrap: "wrap",
    alignItems: "baseline",
    columnGap: "10px",
    margin: "0",
    padding: "3px 8px",
    border: "1px solid var(--border)",
    borderRadius: "5px",
    background: "transparent",
    color: "inherit",
    font: "inherit",
    textAlign: "left",
    cursor: "pointer",
  },
  ".cm-diag-fix:hover, .cm-diag-fix:focus-visible": { backgroundColor: "var(--accent)" },
  ".cm-diag-fix code": { backgroundColor: "transparent", padding: "0" },
  ".cm-diag-when": { color: "var(--muted-foreground)" },
  ".cm-diag-why": { color: "var(--muted-foreground)", fontSize: "11px", textDecoration: "underline", justifySelf: "start" },
};
