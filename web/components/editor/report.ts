import { completionStatus, currentCompletions, selectedCompletion } from '@codemirror/autocomplete';
import { forEachDiagnostic } from '@codemirror/lint';
import { type EditorView, getTooltip, hasHoverTooltips, showTooltip } from '@codemirror/view';
import { compilerState } from '@/lib/cpl';
import type { Settings } from '@/lib/editor-settings';
import type { Sample } from '@/lib/cases';

export type ReportContext = { sample?: Sample; status?: string; output?: string };

const editors = new Map<EditorView, () => void>();

function shortcut(e: KeyboardEvent) {
  if (e.code !== 'KeyR' || !e.altKey || !e.shiftKey || e.ctrlKey || e.metaKey ||
      e.isComposing || e.repeat || e.defaultPrevented) return;
  const target = e.target;
  if (!(target instanceof Element) || target.closest('[role="dialog"], dialog, input, textarea, select')) return;
  if (target.closest('[contenteditable]') && !target.closest('.cm-content')) return;
  // CodeMirror portals tooltips into the page body. A reader can hover a
  // second example without moving keyboard focus out of the first.
  const views = [...editors.keys()];
  const view = views.find(v => hasHoverTooltips(v.state)) ??
    views.find(v => v.dom.contains(target) ||
      v.state.facet(showTooltip).some(t => t && getTooltip(v, t)?.dom.contains(target)));
  if (!view || view.composing) return;
  e.preventDefault();
  e.stopPropagation();
  editors.get(view)!();
}

export function registerReport(view: EditorView, capture: () => void) {
  if (!editors.size) window.addEventListener('keydown', shortcut, true);
  editors.set(view, capture);
  return () => {
    editors.delete(view);
    if (!editors.size) window.removeEventListener('keydown', shortcut, true);
  };
}

function box(el: HTMLElement) {
  const { x, y, width, height } = el.getBoundingClientRect();
  return [x, y, width, height].map(Math.round).join(', ');
}

export function captureReport(view: EditorView, settings: Settings, prefix: string, context?: ReportContext) {
  const { state } = view;
  const position = (offset: number) => {
    const line = state.doc.lineAt(offset);
    return `${line.number}:${offset - line.from + 1}`;
  };
  const lines = [
    `CP Lang ${location.pathname.startsWith('/p/') ? '/play' : location.pathname} · ${process.env.NEXT_PUBLIC_SITE_COMMIT} · ${new Date().toISOString()}`,
    `Selection (line:column, UTF-16): ${state.selection.ranges.map(r =>
      `${r === state.selection.main ? '*' : ''}${position(r.anchor)} → ${position(r.head)}`).join(', ')}`,
    `Compiler: ${compilerState()} · Completion: ${completionStatus(state) ?? 'closed'}`,
  ];
  const options = currentCompletions(state);
  if (options.length) lines.push(`Selected: ${selectedCompletion(state)?.label ?? 'none'} · ${options.length} matches`);
  for (const tip of state.facet(showTooltip)) {
    if (!tip) continue;
    const dom = getTooltip(view, tip)?.dom;
    if (!dom) continue;
    const kind = dom.classList.contains('cm-tooltip-autocomplete') ? 'Completion' :
      dom.querySelector('.cm-diag-card') ? 'Diagnostic' :
      dom.classList.contains('cm-signature-help') ? 'Signature' : 'Hover';
    lines.push('', `${kind} at ${position(tip.pos)} (${box(dom)}):`, dom.innerText);
  }
  forEachDiagnostic(state, (d, from, to) => {
    lines.push(`${d.severity} ${position(from)}–${position(to)}: ${d.message}`);
  });
  if (prefix) lines.push('', 'Setup:', prefix);
  lines.push('', 'Source:', state.doc.toString());
  if (context?.sample?.input) lines.push('', 'Input:', context.sample.input);
  if (context?.sample?.expected !== undefined) lines.push('Expected:', context.sample.expected);
  if (context?.status) lines.push(`Run: ${context.status}`);
  if (context?.output) lines.push('Output:', context.output);
  lines.push('', navigator.userAgent,
    `Viewport ${innerWidth}×${innerHeight} @${devicePixelRatio} · ${document.documentElement.classList.contains('dark') ? 'dark' : 'light'}`,
    `Editor (x, y, w, h): ${box(view.dom)} · scroll: ${view.scrollDOM.scrollLeft}, ${view.scrollDOM.scrollTop}`,
    `Settings: ${JSON.stringify(settings)}`);
  return lines.join('\n');
}
