import type { Card } from "./hover-card";

type Frame = { nodes: ChildNode[]; link: HTMLAnchorElement; scroll: number };

/** Keep CodeMirror's mounted tooltip and the caller's actual DOM, including
 * its solved types, expanded examples and scroll position, across a lookup. */
export function navigableCard(
  root: HTMLElement,
  lookup: (module: string, anchor: string) => Promise<Card | undefined>,
  render: (card: Card, page: string) => HTMLElement,
) {
  const history: Frame[] = [];
  const status = document.createElement("div");
  status.className = "cm-card-status";
  status.setAttribute("role", "status");
  const content = () => root.querySelector<HTMLElement>(".cm-card-content")!;
  let request = 0;

  function back() {
    const frame = history.pop();
    if (!frame) return;
    ++request;
    root.replaceChildren(...frame.nodes);
    if (!history.length) {
      root.style.removeProperty("width");
      root.style.removeProperty("min-height");
    }
    content().scrollTop = frame.scroll;
    if (!root.closest(".cm-completionInfo")) frame.link.focus({ preventScroll: true });
  }

  // A completion loses its selection on blur; keep the editor focused.
  root.addEventListener("mousedown", (event) => {
    if (!(event.target as Element).closest("button, a")) return;
    event.stopPropagation();
    if (root.closest(".cm-completionInfo")) event.preventDefault();
  });
  root.addEventListener("keydown", (event) => {
    if (event.altKey && event.key === "ArrowLeft" && history.length) {
      event.preventDefault();
      back();
    }
  });
  root.addEventListener("click", async (event) => {
    if (event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const link = (event.target as Element).closest("a");
    if (!link || !content().contains(link) || link.origin !== location.origin) return;
    const match = /^\/docs\/ref\/std\/([\w.]+)\/?$/.exec(link.pathname);
    if (!match || !link.hash) return;
    event.preventDefault();
    const ticket = ++request;
    status.textContent = "Loading documentation…";
    root.append(status);
    const card = await lookup(match[1], link.hash.slice(1));
    if (!root.isConnected || request !== ticket) return;
    if (!card) {
      status.textContent = "Couldn’t load this entry. Click the name to retry.";
      return;
    }
    status.remove();
    if (!history.length) {
      const box = root.getBoundingClientRect();
      root.style.width = `${box.width}px`;
      root.style.minHeight = `min(${box.height}px, 60vh)`;
    }
    history.push({ nodes: [...root.childNodes], link, scroll: content().scrollTop });
    const next = render(card, link.pathname + link.hash);
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = "← Back";
    button.className = "cm-card-back";
    button.onclick = back;
    root.replaceChildren(button, ...next.childNodes);
    if (!root.closest(".cm-completionInfo")) button.focus({ preventScroll: true });
  });
  return root;
}
