# Settings

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |

Settings answer "can I make this mine?" A contestant's setup is personal and tuned over
years: keys, font, colours, how much the editor talks. The site should take those preferences
once and honour them on every page that has an editor or code, in every tab, forever.

## What good looks like

A Vim user opens the playground, presses Ctrl+, (or the gear), picks Vim and a larger font.
The editor changes as they click. They go to a Learn chapter: its runnable examples use Vim
and the larger font. They open the site on their laptop from a settings link: same setup. They
never see a settings page again.

## Who changes settings, and when

| Moment | Need |
|---|---|
| First minute, wrong muscle memory | keymap, found within 10 seconds |
| Reading on a projector or phone | font size, wrap |
| Light room / dark room | theme, following the system by default |
| The editor is too chatty or too quiet | when completion opens, how much hover shows |
| A second device | carry everything over without an account |
| Something feels off | see what is non-default and reset it |

## Design principles

1. **One store, every surface.** The playground, docs examples, Learn exercises, practice,
   error pages and share links all read the same settings, live.
2. **Good defaults, few settings.** Each setting exists because real people differ on it;
   anything with one right answer is not a setting (formatting style, colours' meaning).
3. **Presentation only.** No setting changes what a program means or what the compiler
   accepts.
4. **No account needed.** Stored in the browser; portable by link or file; an account, if
   one ever exists, only syncs the same blob.
5. **Instant and reversible.** Changes apply as they are made, with no Save button;
   "modified" markers and per-setting reset.

## Anatomy

A panel that slides over the right side (not a separate page, so the effect is visible in the
editor behind it), with a search box and four groups:

```text
┌ Settings ──────────────────────────── search… ─┐
│ KEYS                                           │
│   Keymap            (•) VS Code ( ) Vim ( ) Emacs ( ) Sublime      │
│   Accept completion (•) Enter and Tab ( ) Tab only                 │
│   Show all keys ▸                              │
│ EDITOR                                         │
│   Font size   [ 13 ]   Font  [ site mono ▾ ]  Ligatures [ ]        │
│   Tab width   [ 4 ]    Word wrap [ ]   Line numbers [x]            │
│   Indent guides [x]    Bracket colours [ ]   Minimap [ ]           │
│ HELP WHILE TYPING                              │
│   Completion  (•) as I type ( ) only on Ctrl+Space                 │
│   Hover       (•) full card ( ) compact        Delay [ 300 ms ]    │
│   Insert method parentheses [x]   Automatic parameter hints [x]     │
│   Inlay type hints [ ]     Cost hints in loops [ ]                 │
│   Errors      (•) as I type ( ) on Run                             │
│ RUN                                            │
│   Format on Run [ ]   Run on change [ ]   Show time [x]            │
│ APPEARANCE                                     │
│   Theme  (•) System ( ) Dark ( ) Light     Reduced motion [system] │
│ ─────────────────────────────────────────────  │
│   Copy settings link · Export · Import · Reset all                 │
└────────────────────────────────────────────────┘
```

Each row shows its default; a changed row gets a dot and a reset arrow.

## Worked examples

1. **Keymap to Vim**: applies to every editor on the site at once, including read-only
   examples (motions and yank work there). The status bar shows the mode. "Show all keys"
   lists each command with its key in the chosen keymap.
2. **A second device**: "Copy settings link" gives `cp-lang.org/play?settings=…`; opening it
   asks "Use these settings?" once, then stores them.
3. **Chattiness**: a contest-focused user sets completion to Ctrl+Space only and hover to
   compact; a learner leaves both full. Both are honoured in docs examples too.
4. **A projector**: changing font size enlarges the editor and docs' code blocks.
   Ctrl+= remains browser zoom, per [editor shortcuts](editor-editing.md#shortcuts-without-surprises).
5. **Reset**: "Reset all" returns to defaults after a confirm, with Undo in the toast.
6. **Keyboard-only**: the panel is fully operable by keyboard; Esc closes; focus returns to
   the editor.

## Behaviour and storage

- One `localStorage` key, versioned, with a migration for each version; unknown fields are
  kept, so an older tab never destroys a newer tab's settings.
- Live across tabs via the `storage` event.
- Read before first paint (an inline script, as the theme is today) so there is no flash of
  default theme or font.
- A share link never carries the sharer's settings into someone else's browser silently.
- The VS Code extension has its own settings under the same names where the meaning is the
  same (`cpl.hover.detail`, `cpl.completion.trigger`).

## States

| State | What shows |
|---|---|
| Storage unavailable (private mode) | settings work for the session; a note says they won't persist |
| Corrupt or too-new stored value | defaults, with the old value kept for export |
| Phone | the panel is a full-screen sheet; the keymap group is hidden when there is no hardware keyboard |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| T1 | Every setting applies on every editor surface (playground, docs example, Learn, practice) | browser test: set each, read it back on each surface |
| T2 | Changes apply live, across tabs, and survive reload | browser test with two pages |
| T3 | No flash of default theme/font on load | browser test capturing first paint |
| T4 | Settings link and export/import round-trip | unit test |
| T5 | Every setting has a default, a reset and appears in search | lint over the settings table |
| T6 | The parity table passes under each keymap that defines the row | `editor-parity.mjs` parameterised by keymap |
| T7 | The panel is keyboard-operable and passes axe | browser test |

## Prior art

- **VS Code**: searchable settings, modified markers, per-setting reset. Taken.
- **LeetCode / CodeSandbox / Replit**: keymap and font in an editor settings popover; the
  minimum contestants expect.
- **Rust playground**: a small config menu stored locally. Proof that no account is needed.
- **Left out**: per-project settings, arbitrary key rebinding (a keymap choice covers nearly
  everyone; rebinding can come later behind "Show all keys").

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What settings must offer |
|---|---|---|
| **Never opening settings** | most users | good defaults, and choices offered *in place* the first time they matter: the first Vim-like `Esc`+`:` offers Vim keys; the first C++/Java/Python toggle is remembered |
| **Learning vs competing** | the same person on Sunday and in a contest | two **presets**: *Learner* (full hover cards, inline error text, side cards, hints) and *Contest* (compact cards, quiet completion, focus layout); one switch in the header, each preset editable |
| **A new device** | laptop to desktop | a settings link or code that carries everything, including personal template and snippets; no account needed |
| **A shared or lab computer** | school, onsite contest | "don't keep anything on this computer" (session-only), and "erase everything here" |
| **Finding a setting** | "how do I turn off the popup" | search in the panel; every popup's own menu has "settings for this" that opens the right row |
| **Regretting a change** | something looks wrong | each changed setting is marked, with reset-one and reset-all; changes preview live before the panel closes |
| **Own keys** | one shortcut clashes with the browser or habit | a keybinding editor on top of the keymap, with conflict detection |
| **Accessibility needs** | low vision, dyslexia, motion sensitivity | presets: high contrast, larger text everywhere (not only the editor), a dyslexia-friendly font, reduced motion; honouring the system's settings by default |

### Further improvements

1. **Settings hold the user's own material**: personal template, snippets, preferred "coming
   from" language, judge limits (source size), default compare mode.
2. **Your data, visibly yours**: a "Data" tab listing what is stored in this browser (programs,
   cases, progress, history) with export-all and delete-all.
3. **Settings as text**: a JSON view for people who prefer it, with the same names as the
   VS Code extension so one file serves both.
4. **Layouts are remembered**: panel sizes and which panels are open, per surface.
5. **No setting changes meaning**: listed again because presets make it tempting; a preset
   changes how much is shown, never what the program does or how it is checked.

### New rules

| # | Rule | Check |
|---|---|---|
| T8 | Switching preset changes only presentation settings, and switching back restores them | browser test |
| T9 | Session-only mode writes nothing to storage | browser test inspecting storage |
| T10 | Every popup kind links to its own setting | browser test |
| T11 | Export then import on a clean profile reproduces all settings, template and snippets | browser test |

## Open questions for Ryan

1. **Errors "on Run" only** as an option: some contestants prefer a quiet editor. Include?
2. Anything you personally want configurable that is not listed?

## Gap from today (2026-12-31)

The gear or Ctrl/Cmd+, opens shared settings: VS Code, Vim and Emacs-style keys,
font size, tab width, wrapping, line numbers, inlay type hints, automatic parameter hints, formatting on save, the format line width and
the site theme. **Show format width guide** draws a vertical line at the selected column without
wrapping text or adding horizontal scroll. It is off by default.
The line width (60 to 200 columns, default 100) is sent to the language server with
every Format and applies only to a file in no project: a `cp.toml [fmt]` wins, so `cpl fmt` and
the editor never disagree inside a project. **Insert method parentheses** is on by default: accepting a method
completes the call, placing the cursor inside if arguments are required. Turn it off
to insert just the name. Inlay type hints are off by default. Turn them on to see the compiler's
type after an inferred name (`let n = 1` displays as `let n: Int = 1`); the label is
not source text. It clears on edit until the new answer arrives. No cost hints yet.

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
