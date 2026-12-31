# Settings

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Draft for Ryan's review |

Settings answer "can I make this feel like my own setup?" A contestant arrives with years of
muscle memory (Vim keys, a font size, 2-space indents); the site honours it everywhere, once.

## What good looks like

The gear in the header (and Ctrl+,) opens one Settings panel. Choosing Vim there makes the
playground, every runnable docs example, Learn exercises and practice problems use Vim at once,
in every open tab, and after a reload. A "Copy settings link" carries them to another browser.

## Worked examples

1. **Keymap**: VS Code (default), Vim, Emacs, Sublime; a key reference lists the bindings in
   force, and the editor-parity rows are checked per keymap.
2. **Editor**: theme (system, dark, light), font size, tab width display, line numbers,
   word wrap, format on Run, hover detail (card or compact), completion on typing or only
   Ctrl+Space.
3. **Run**: default stdin source (cases or one box), time limit shown, show the C++ panel.

**Is three enough?** Also accessibility (reduced motion, larger hit targets), and "reset to
defaults". The VS Code extension keeps its own settings, under the same names where they
mean the same thing.

## Rules

1. **One store, every surface**: settings live in one versioned `localStorage` key read by
   every editor instance; a change applies live across tabs (`storage` event).
2. **Defaults are VS Code's** (`ux/editor-editing.md`); a setting never changes semantics,
   only presentation and keys.
3. **Discoverable**: gear in the header, Ctrl+, and a link from the playground toolbar.
4. **Portable**: a settings link (query string) imports them; export/import as JSON.
5. **Checked**: a browser test sets each setting once and reads it back on another surface.

## Prior art

- VS Code settings UI (search, defaults shown); CodeSandbox and LeetCode editor settings
  (keymap choice); the Rust playground's config menu.

## Gap from today (2026-12-31)

- No settings at all: theme follows the site toggle; keymap, font and the rest are fixed.
