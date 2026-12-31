# Editing keys, Find and Format

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Draft for Ryan's review |

A contestant's hands know VS Code. Every key they bring does the same thing here (site/R23).

## What good looks like

Select `a + b`, type `(`: `(a + b)`. Ctrl+/ comments the line. Alt+click adds a cursor; Ctrl+D
selects the next match. Ctrl+F opens the editor's Find, not the browser's. Shift+Alt+F formats.
Enter after `:` indents; Backspace in leading space removes one level. The caret is visible in
both themes.

## Worked examples

1. Select `a[i] + b`, type `(` → `(a[i] + b)`; type `"` on a selection → quoted.
2. Double-click `n`, Ctrl+D twice, type `m`: three occurrences renamed at once (and F2 renames
   every use semantically).
3. Paste badly indented code, Shift+Alt+F: formatted; one Ctrl+Z restores it.

**Is three enough?** The editor-parity list is the exhaustive form; these are its three
categories (insertion, multi-cursor, whole-file).

## Rules

1. **VS Code default keymap**, switchable to Vim/Emacs/Sublime in Settings
   (`ux/site-settings.md`), for every editing key; a key we don't support does nothing, never
   something else.
2. **Format on demand** (button and Shift+Alt+F), never on every keystroke; formatting a file
   with an error formats what parses and leaves the rest.
3. **Edits survive a reload** (site/R12) and undo history spans Format.
4. **Indentation is the language's**: after `:` indent, a dedent keyword (`else:`) dedents.

## Prior art

- VS Code defaults; Monaco in the TypeScript and Rust playgrounds.

## Gap from today (2026-12-31)

- Ctrl+D (select next match) and Ctrl+Shift+K (delete line) aren't checked rows yet.
- Every row in this spec should be an `editor-parity.mjs` case; about half are.
