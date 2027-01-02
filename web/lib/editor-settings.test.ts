import { afterEach, expect, it, vi } from 'vitest';
import { decodeSettings, defaults, encodeSettings, updateSettings } from './editor-settings';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

it('only imports known settings, restoring defaults for absent keys', () => {
  const values = { ...defaults, keymap: 'Vim', wrap: true, lineWidth: 80, widthGuide: true, inlayHints: true, parameterHints: false, methodParentheses: false } as const;
  expect(decodeSettings('{"version":1,"lineWidth":300}')).toBeUndefined();
  expect(decodeSettings(encodeSettings(values))).toEqual(values);
  expect(decodeSettings('{"version":1,"wrap":true,"other":4}')).toEqual({ ...defaults, wrap: true });
  for (const raw of ['{', 'null', '{"version":2}', '{"version":1,"wrap":"false"}',
    '{"version":1,"keymap":"x"}', '{"version":1,"inlayHints":1}', '{"version":1,"methodParentheses":"off"}',
    '{"version":1,"parameterHints":"off"}', '{"version":1,"fontSize":1000}']) {
    expect(decodeSettings(raw)).toBeUndefined();
  }
});

it('merges concurrent changes and preserves fields introduced by another tab', () => {
  let saved = '{"version":1,"other":4}';
  vi.stubGlobal('localStorage', {
    getItem: () => saved,
    setItem: (_key: string, raw: string) => { saved = raw; },
  });
  updateSettings({ wrap: true });
  expect(JSON.parse(saved)).toEqual({ ...defaults, wrap: true, version: 1, other: 4 });
  saved = encodeSettings({ ...defaults, keymap: 'Emacs' });
  updateSettings({ numbers: false });
  expect(decodeSettings(saved)).toEqual({ ...defaults, keymap: 'Emacs', numbers: false });
});

it('never overwrites a version it cannot read or requires storage to work', () => {
  const setItem = vi.fn();
  vi.stubGlobal('localStorage', { getItem: () => '{"version":2}', setItem });
  updateSettings({ wrap: true });
  expect(setItem).not.toHaveBeenCalled();
  vi.stubGlobal('localStorage', { getItem: () => { throw new Error('blocked'); } });
  expect(() => updateSettings({ fontSize: 14 })).not.toThrow();
});
