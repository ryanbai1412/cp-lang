'use client';

import { EditorInput } from '@/components/ui/editor-input';
import { Dialog } from 'radix-ui';
import { RotateCcw, Settings as Gear, X } from 'lucide-react';
import { useTheme } from 'next-themes';
import { useEffect, useRef, useState } from 'react';
import { Hint } from '@/components/hint';
import { useShortcut } from '@/components/ui/shortcut';
import { Button } from '@/components/ui/button';
import { ChoiceSelect } from '@/components/ui/choice-select';
import { choices, decodeSettings, defaults, encodeSettings, type Settings, updateSettings, useEditorSettings } from '@/lib/editor-settings';

const baseLabels = {
  keymap: 'Keymap', fontSize: 'Font size', tabWidth: 'Tab width',
  wrap: 'Word wrap', numbers: 'Line numbers', inlayHints: 'Inlay type hints',
  parameterHints: 'Automatic parameter hints',
  methodParentheses: 'Insert method parentheses', formatOnSave: 'Format on save',
  lineWidth: 'Format line width',
  widthGuide: 'Show format width guide',
  multitest: 'Multitest tools',
} satisfies Record<keyof Settings, string>;

const sections = {
  Appearance: ['fontSize', 'numbers', 'wrap'],
  'Editing & hints': ['keymap', 'tabWidth', 'inlayHints', 'parameterHints', 'methodParentheses'],
  Formatting: ['formatOnSave', 'lineWidth', 'widthGuide'],
  Playground: ['multitest'],
} as const satisfies Record<string, readonly (keyof Settings)[]>;

const openEvent = 'cp-open-editor-settings';
export function SettingsButton() {
  return (
    <Hint label="Editor settings" shortcut="Mod+,">
      <Button size="sm" variant="ghost" aria-label="Editor settings"
        onClick={() => window.dispatchEvent(new Event(openEvent))}>
        <Gear />
      </Button>
    </Hint>
  );
}

export function EditorSettings() {
  const labels = { ...baseLabels, formatOnSave: `Format on ${useShortcut('Mod+S')}` };
  const shortcuts: Partial<Record<keyof Settings, string>> = {
    keymap: 'Shift+F1 for documentation at the caret · Esc to return',
    parameterHints: 'Ctrl+Shift+Space to show on demand',
    lineWidth: `Target columns for Format (${useShortcut('Shift+Alt+F')})`,
    multitest: 'Highlight matching input and output, inspect tests and extract individual cases.',
  };
  const [open, setOpen] = useState(false);
  const [incoming, setIncoming] = useState<Settings>();
  const [note, setNote] = useState('');
  const [filter, setFilter] = useState('');
  const [undo, setUndo] = useState<Settings>();
  const [manual, setManual] = useState('');
  const focus = useRef<HTMLElement | null>(null);
  const { values, issue } = useEditorSettings();
  const { theme, setTheme } = useTheme();
  useEffect(() => {
    const show = () => {
      focus.current = document.activeElement as HTMLElement | null;
      setOpen(true);
    };
    const keys = (e: KeyboardEvent) => {
      if (e.key !== ',' || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      e.preventDefault();
      if (!open) show();
    };
    window.addEventListener(openEvent, show);
    window.addEventListener('keydown', keys, true);
    return () => {
      window.removeEventListener(openEvent, show);
      window.removeEventListener('keydown', keys, true);
    };
  }, [open]);

  useEffect(() => {
    const url = new URL(window.location.href);
    const raw = url.searchParams.get('settings');
    if (raw === null) return;
    const decoded = decodeSettings(raw);
    if (decoded) setIncoming(decoded);
    else setNote('This settings link is invalid or from a newer version.');
    setOpen(true);
    url.searchParams.delete('settings');
    window.history.replaceState(window.history.state, '', url);
  }, []);

  function change(patch: Partial<Settings>) {
    setUndo(undefined);
    setManual('');
    setNote('');
    updateSettings(patch);
  }
  async function share() {
    const url = new URL('/play/', window.location.origin);
    url.searchParams.set('settings', encodeSettings(values));
    try {
      await navigator.clipboard.writeText(url.href);
      setNote('Editor settings link copied. Site theme stays on this device.');
    } catch {
      setManual(url.href);
    }
  }
  const matches = (s: string) => s.toLowerCase().includes(filter.trim().toLowerCase());
  const groups = Object.entries(sections).map(([title, items]) => ({
    title, keys: items.filter(k => matches(`${title} ${labels[k]} ${choices[k].join(' ')} ${shortcuts[k] ?? ''}`)),
  }));
  const keys = groups.flatMap(group => group.keys);
  const appearance = matches('appearance site theme system dark light');
  const select = 'rounded-md border bg-background px-2 py-1.5 text-sm';
  return (
    <Dialog.Root open={open} onOpenChange={(next) => {
      setOpen(next);
      if (!next) {
        setFilter('');
        setNote('');
        setIncoming(undefined);
        setManual('');
        setUndo(undefined);
      }
    }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-fd-overlay" />
        <Dialog.Content tabIndex={0} className="fixed inset-y-0 end-0 z-50 flex w-full flex-col gap-6 overflow-y-auto scroll-pt-28 border-s bg-background p-5 text-foreground shadow-xl sm:max-w-md"
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            focus.current?.focus({ preventScroll: true });
          }}>
          <div className="sticky -top-5 z-10 -mx-5 -mt-5 space-y-3 border-b bg-background px-5 py-3">
            <div className="flex items-center justify-between">
              <Dialog.Title className="text-lg font-semibold">Editor settings</Dialog.Title>
              <Dialog.Close asChild><Button size="sm" variant="ghost" aria-label="Close settings"><X /></Button></Dialog.Close>
            </div>
            {!incoming && <EditorInput type="search" className={`${select} w-full`} placeholder="Find a setting" aria-label="Find a setting"
              value={filter} onChange={(e) => {
                setFilter(e.target.value);
                e.currentTarget.closest('[role=dialog]')?.scrollTo(0, 0);
              }} />}
          </div>
          <Dialog.Description className={issue ? "text-xs text-muted-foreground" : "sr-only"}>
            {issue ? 'Changes apply in this tab only. ' : 'Editor preferences for this browser.'}
            {issue === 'invalid' && 'Your saved settings could not be read and were left untouched.'}
            {issue === 'storage' && 'Browser storage is unavailable.'}
          </Dialog.Description>
          {incoming ? (
            <>
              <p>Use these editor settings?</p>
              <dl className="space-y-2 text-sm">
                {keys.map((k) => <div key={k} className="flex justify-between"><dt>{labels[k]}</dt><dd>{String(incoming[k])}</dd></div>)}
              </dl>
              <Button onClick={() => { change(incoming); setUndo(values); setIncoming(undefined); }}>Apply settings</Button>
              <Dialog.Close asChild><Button variant="outline">Cancel</Button></Dialog.Close>
            </>
          ) : (
            <>
              {groups.map(({ title, keys }) => {
                const themeRow = title === 'Appearance' && appearance;
                if (!keys.length && !themeRow) return null;
                return <section key={title} aria-label={title} className="space-y-2">
                  <h3 className="text-sm font-semibold">{title}</h3>
                  <div className="divide-y rounded-lg border px-3">
                    {themeRow && <label className="pr-10 flex min-h-14 items-center justify-between gap-2 text-sm">
                      Site theme
                      <ChoiceSelect aria-label="Site theme" value={theme ?? 'system'} onChange={setTheme}
                        options={['System', 'Light', 'Dark'].map(label => ({ label, value: label.toLowerCase() }))} />
                    </label>}
                    {keys.map((k) => (
                      <div key={k} className="flex min-h-14 scroll-mt-28 items-center gap-2 py-2">
                        <label className="flex flex-1 items-center justify-between gap-2 text-sm">
                          <span>
                            {labels[k]}
                            {shortcuts[k] && (
                              <small id={`shortcut-${k}`} className="block text-muted-foreground">{shortcuts[k]}</small>
                            )}
                          </span>
                          {typeof values[k] === 'boolean'
                            ? <input type="checkbox" checked={Boolean(values[k])} className="size-4 shrink-0"
                                aria-label={labels[k]} aria-describedby={shortcuts[k] && `shortcut-${k}`}
                                onChange={(e) => change({ [k]: e.target.checked })} />
                            : <ChoiceSelect value={String(values[k])}
                                aria-label={labels[k]} aria-describedby={shortcuts[k] && `shortcut-${k}`}
                                options={choices[k].map(v => ({ value: String(v), label: v === 'Emacs' ? 'Emacs-style' : String(v) }))}
                                onChange={v => change({ [k]: typeof defaults[k] === 'number' ? Number(v) : v })} />}
                        </label>
                        <Button className={defaults[k] === values[k] ? "invisible" : undefined} size="icon-sm" variant="ghost" title={`Reset to ${defaults[k]}`}
                          aria-label={`Reset ${labels[k]}`} onClick={() => change({ [k]: defaults[k] })}><RotateCcw /></Button>
                      </div>
                    ))}
                  </div>
                </section>;
              })}
              {!appearance && !keys.length && <p className="text-sm">No matching settings.</p>}
              <div className="flex flex-wrap gap-2">
                <Button size="sm" variant="outline" onClick={share}>Copy settings link</Button>
                {undo ? <Button size="sm" onClick={() => change(undo)}>Undo</Button>
                  : <Button size="sm" variant="ghost" onClick={() => { change(defaults); setUndo(values); }}>Reset editor</Button>}
              </div>
              {manual && <input className={select} aria-label="Copy settings link manually" readOnly onFocus={(e) => e.target.select()} value={manual} />}
              <p role="status" className="text-sm text-muted-foreground">{note}</p>
            </>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
