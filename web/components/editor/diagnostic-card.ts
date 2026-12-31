// A diagnostic as the editor shows it on hover: what is wrong, each fix as a
// row that says what it writes and when to pick it, and the code's page
// (handbook/design/ux/editor-diagnostics.md).

export type CardFix = { title: string; apply: () => void };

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

/** The card of a diagnostic whose text is `message` (its notes and help on their own lines). */
export function diagnosticCard(message: string, code: string, fixes: CardFix[]): HTMLElement {
  const card = document.createElement("div");
  card.className = "cm-diag-card";
  const [said, ...lines] = message.split("\n");
  const head = el("div", "cm-diag-said", card);
  inline(head, said);
  for (const line of lines) {
    const [, label, text] = /^(note|help): (.*)$/.exec(line) ?? [null, "", line];
    // The help of a diagnostic with fixes is its first fix's title: the row below says it.
    if (label === "help" && fixes.some((f) => f.title === text)) continue;
    const row = el("div", "cm-diag-line", card);
    if (label) el("span", "cm-diag-label", row).textContent = label;
    inline(el("span", "", row), text);
  }
  if (fixes.length) {
    const list = el("div", "cm-diag-fixes", card);
    el("span", "cm-diag-label", list).textContent = "fix";
    for (const fix of fixes) {
      // `write `x ?? -1`: -1 when it is None` is the edit and when to pick it.
      const [, what, when] = /^write `([^`]+)`(?:: (.*))?$/.exec(fix.title) ?? [null, null, null];
      const button = el("button", "cm-diagnosticAction cm-diag-fix", list);
      button.type = "button";
      if (what) {
        el("code", "", button).textContent = what;
        if (when) inline(el("span", "cm-diag-when", button), when);
      } else inline(button, fix.title);
      button.onclick = fix.apply;
    }
  }
  if (/^[EWR]\d{4}$/.test(code)) {
    const why = el("a", "cm-diag-why", card);
    why.href = `/errors/${code}`;
    why.target = "_blank";
    why.rel = "noopener";
    why.textContent = `Why? ${code}`;
  }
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
