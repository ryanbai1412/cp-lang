# Editing: keys, selection, Find, Format, navigation

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Semantics | `plan/next/design/editor/features/navigation.md`, `structure.md`; site/R23 |

Editing is the surface nobody notices until one key does the wrong thing. A contestant's hands
have years of an editor in them. The browser editor earns trust by being indistinguishable
from that editor for everything hands do without thinking, and by adding the few things a
language-aware editor can do that a plain one cannot.

## What good looks like

A contestant pastes a 40-line solution from their C++ notes, half converted. They select a
condition and type `(`: it wraps. Ctrl+D three times and type: three names change together.
Ctrl+/ comments a block. They press F2 on a function and rename it everywhere. Shift+Alt+F
tidies the indentation. Ctrl+Z walks back through all of it step by step. At no point did they
think about the editor. A Vim user did the same with Vim keys, because they chose Vim once in
Settings.

## Who edits, and what they expect

| Habit they bring | What must be true |
|---|---|
| VS Code defaults (most) | every default key works; none does something else |
| Vim / Emacs / Sublime | one setting, real emulation (modes, registers, `.`), everywhere on the site |
| Python indentation | Enter keeps or increases indent after `:`; Backspace removes one level; paste re-indents |
| Bracket discipline | pairs auto-close, type-over the closer, wrap a selection, delete as a pair |
| Mouse | double-click a word, triple a line, Alt+click more cursors, drag to select columns with Shift+Alt |
| IDE navigation | F12 definition, Shift+F12 references, F2 rename, Ctrl+Shift+O symbols, Alt+← back |

## Design principles

1. **VS Code is the reference** (site/R23). Where VS Code has a default behaviour, ours is the
   same; a difference is a bug with a row in the parity table.
2. **A key we do not support does nothing**, never something else (the browser's Find, a
   page navigation, losing the text).
3. **The language shapes the editing**: indentation, comment toggling, bracket pairs,
   word boundaries (`first_ge` is one word for double-click, two for Ctrl+→ sub-word
   movement), and selection growth all follow CP Lang's grammar.
4. **Every edit is undoable in the steps the user made**: a Format, a fix, a rename and an
   accepted completion with its import are each one step.
5. **Settings travel** (`site-settings.md`): keymap, font size, tab width, wrap.

## The parity table

This is the exhaustive form; each row is one browser test. Rows marked · are checked today.

**Typing and pairs**

| Action | Result | |
|---|---|---|
| type `(`, `[`, `{`, `"` | closer inserted, caret between | · |
| type the closer when it is next | typed over | · |
| selection + opener | wrapped, selection kept | · |
| Backspace between an empty pair | both deleted | |
| `"` inside a string or comment | no auto-pair | |
| Enter after a line ending `:` | next line indented one level | · |
| Enter in the middle of `[a, │b]` | continuation indent | |
| Enter on an indented line | same indent | · |
| typing `else:` / `elif` / a `match` arm on an over-indented line | dedents to its `if` | |
| Backspace in leading whitespace | removes one indent level | |
| Tab / Shift+Tab with a selection | indent / outdent the lines | · |
| Tab with no selection | indent, or accept completion/next snippet stop when one is active | |
| paste multi-line code | re-indented to the caret's level, relative indents kept | |

**Selection and cursors**

| Action | Result | |
|---|---|---|
| double / triple click | word / line | |
| Shift+Alt+→ / ← | grow / shrink selection by syntax (name, call, statement, block) | |
| Ctrl+D | add next occurrence | |
| Ctrl+Shift+L | select all occurrences | |
| Alt+click | add a cursor | · |
| Ctrl+Alt+↑/↓ | add a cursor above/below | |
| Shift+Alt+drag | column selection | |
| Esc | back to one cursor | |

**Lines**

| Action | Result | |
|---|---|---|
| Ctrl+/ | toggle `//` on the lines, at the block's indent | · |
| Alt+↑/↓ | move line(s), re-indenting across blocks | |
| Shift+Alt+↑/↓ | duplicate | |
| Ctrl+Shift+K | delete line | |
| Ctrl+Enter | Run (`editor-run.md`); VS Code's "insert line below" is unbound (open question 1) | |
| Ctrl+] / Ctrl+[ | indent / outdent | |
| Ctrl+X / Ctrl+C with no selection | cut / copy the line | |

**Find and replace**

| Action | Result | |
|---|---|---|
| Ctrl+F | the editor's Find, seeded with the selection | · |
| Enter / Shift+Enter, F3 | next / previous | |
| Ctrl+H | replace; case, whole word, regex toggles | |
| Alt+Enter in Find | select all matches | |
| Esc | closes, caret at the match | |

**Language-aware**

| Action | Result | |
|---|---|---|
| Shift+Alt+F, Format button | format the file; the caret stays on its token | · |
| F12 / Ctrl+click | go to definition (std opens read-only in a peek) | |
| Alt+F12 | peek definition inline | |
| Shift+F12 | references in this file | |
| F2 | rename, with a preview of the count | |
| Ctrl+Shift+O | go to symbol in file | |
| Ctrl+G | go to line | |
| Alt+← / → | back / forward through jumps | |
| Ctrl+Shift+\ | jump to matching bracket | |
| Ctrl+Shift+[ / ] | fold / unfold a block | |
| F8, Ctrl+. | next problem, quick fix (`editor-diagnostics.md`) | |
| Ctrl+Space, Ctrl+Shift+Space, Ctrl+K Ctrl+I | completion, signature, hover | |
| Ctrl+, | Settings | |
| F1 / Ctrl+Shift+P | command palette listing every command with its key | |

**Rendering**

| Thing | Result | |
|---|---|---|
| caret | visible in both themes, blinks, thick enough to find | · |
| selection | visible over every token colour; matching occurrences of the selected word highlighted | |
| bracket under caret | its pair highlighted | |
| indent guides | shown; the active block's guide stronger | |
| colours | the grammar's, identical to docs code blocks (site/R16) | · |
| semantic colours | a domain, a `var`, a std name are distinguishable (from the checker) | |
| line numbers, current line | shown; active line number stronger | |
| long lines | scroll; wrap is a setting | |
| font ligatures, size | settings; Ctrl+= / Ctrl+- zoom the editor only | |

## Format

Format is one command and one style (no options), so every example, hover and program looks
the same. Design points:

- **On demand** by default; "format on Run" is a setting. Never on each keystroke.
- **Works on broken code**: formats every item that parses, leaves the rest byte for byte.
- **Stable caret and scroll**: the caret stays on the same token, the view does not jump.
- **One undo step**, and a toast when nothing changed ("already formatted").
- **Selection format** when there is a selection.

## Worked examples

1. **Wrap and type-over**: select `a[i] + b`, type `(` → `(a[i] + b)` with the selection kept;
   type `)` at the closer → the caret moves over it.
2. **Rename three ways**: Ctrl+D on `n` selects textual matches (fast, may be wrong in other
   scopes); F2 renames the binding the checker resolved (right, slower by one key). The F2 box
   says "5 uses".
3. **Paste a C++ block**: indentation is re-based; the habits diagnostics light up; "Fix all
   like this" converts `.size()`; Format finishes.
4. **Vim**: `ci(`, `.`, `:%s/a/b/g`, visual block, registers work; Esc leaves insert mode and
   does not close panels first unless one is focused; `:w` runs Format-and-Run (a setting).
5. **Go to a std definition**: F12 on `dijkstra` opens a read-only peek of `std/graph.cp` at
   the function, with Docs ↗; the user's file does not navigate away.
6. **Phone**: a key row above the keyboard with Tab, `(` `)` `[` `]` `:` `=` and arrows;
   selection handles; long-press for hover.

## States

| State | What shows |
|---|---|
| Read-only (std peek, docs examples before "Edit") | caret hidden; keys that edit do nothing; "Edit a copy" offered |
| Large paste (> 5k lines) | stays responsive; analysis catches up with a progress line |
| Browser shortcut conflicts (Ctrl+W, Ctrl+T, Ctrl+N) | cannot be taken; never rebound, documented in the key list |
| Lost focus | caret greys; Ctrl+Enter still runs when the page is focused |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| E1 | Every row of the parity table behaves as stated, in each keymap that defines it | `editor-parity.mjs`, one case per row (about 30 of ~70 exist) |
| E2 | No supported key falls through to the browser | browser test: Ctrl+F, Ctrl+H, Ctrl+G, Ctrl+D, F1, F3 |
| E3 | Indentation rows match the formatter: typing a program line by line yields formatted code | test replaying corpus programs keystroke by keystroke |
| E4 | Format is idempotent, keeps the caret's token, one undo step, safe on broken code | fmt tests (exist) + browser test |
| E5 | Editor colours equal docs colours for the same code | site/R16 (exists) |
| E6 | Caret and selection contrast in both themes | site/R14 contrast check extended |
| E7 | Rename and go-to-definition agree with the checker's resolution | API goldens (exist for definition) |
| E8 | The command palette lists every command with its current key | browser test |

## Prior art

- **VS Code / Monaco**: the reference keymap and behaviours.
- **CodeMirror 6**: what we build on; its defaults differ from VS Code in a dozen places
  (Ctrl+D, Alt+↑, Ctrl+Shift+K exist as extensions that must be turned on), which is the
  parity table's reason to exist.
- **JetBrains**: syntax-aware selection growth (Ctrl+W), the best single feature for editing
  expressions.
- **Zed, Helix**: multi-cursor as a first-class habit.
- **Replit, CodeSandbox, LeetCode**: keymap choice in settings; a phone key row.

## Second pass: journeys we missed, and further improvements

The first pass covered keystrokes. A contest is more than keystrokes: several problems, a
template, wrong turns, and code that gets revised.

### Journeys the first pass missed

| Journey | Who and when | What editing must offer |
|---|---|---|
| **Starting a problem** | new problem, blank page | "New from template": the user's own template (kept in settings) or built-ins (single test, multitest, interactive stub); Competitive Companion fills the name and samples |
| **Several problems at once** | A, B and C open in a contest | named tabs, each with its own code, cases and undo history, all persisted; Ctrl+1..9 switches |
| **A wrong turn** | "the version before I added the second dimension worked" | local history: a snapshot at every Run, labelled with its result ("passed 2/3"); view, diff and restore |
| **Revising** | the DP needs another dimension; the function needs a parameter | refactors that match contest edits: rename, extract variable/function, add a parameter (updating callers), `let` → `var`, wrap the body in a multitest loop, change a key of a `@memo` |
| **Pasting foreign code** | a C++ snippet from an old solution | pasted as is, then the habit diagnostics offer grouped fixes (`editor-diagnostics.md`); nothing is silently rewritten |
| **Taking code out** | submit, or save | Download `.cp`, Copy C++, copy with colours for a blog post |
| **Bringing code in** | a file from disk | drag and drop or Open; opens in a new tab |
| **Keyboard-only and screen readers** | | Esc then Tab leaves the editor; every command is in the palette; announcements for errors and run results |
| **A long solution** | 300 lines with helper functions | sticky function header while scrolling, folding, go to symbol, bracket-pair colours, matching-bracket and same-name highlights |

### Further improvements

1. **Personal snippets**, kept in settings and offered by completion; the contest snippets we
   ship are just the default set.
2. **Inline hints, on a key.** Types of `let`s and parameter names at call sites appear while
   a modifier is held (or always, by setting): the information without the clutter.
3. **Focus mode**: hide the site header and side panels; editor and tests only.
4. **Undo survives reload**, per tab.
5. **Large pastes and long lines** stay responsive (a 100 000-character input pasted by
   mistake into the editor must not freeze the page; offer "move to a test case").
6. **Vim users' expectations**: `:w` runs or formats (by setting), `jk` escape is mappable,
   the status line shows the mode, and Esc never closes a panel while in insert mode.
7. **A keyboard-shortcuts sheet** on `?`, generated from the active keymap, and a five-minute
   "learn the editor" walk in Learn.

### New rules

| # | Rule | Check |
|---|---|---|
| E9 | Tabs keep separate code, cases and undo, and survive reload | browser test |
| E10 | Every Run records a restorable snapshot with its result | browser test |
| E11 | Each listed refactor produces code that still compiles on a suite of programs | API tests |
| E12 | Esc then Tab leaves the editor; the palette lists every command | browser test + axe |
| E13 | Pasting 1 MB does not block input for more than 100 ms | perf test |

## Open questions for Ryan

1. **Ctrl+Enter** is Run here but "insert line below" in VS Code. Keep Run (every playground
   does) and leave insert-line-below unbound?
2. **Vim** via `@replit/codemirror-vim`: good enough to offer at launch of Settings?
3. **Semantic colouring** (domains, `var`s, std names coloured by meaning): on by default?

## Gap from today (2026-12-31)

Checked today: pairs and wrap, comment toggle, Tab indent, Alt+click, Find, Format, caret
visibility, grammar colours. Not present or not checked: Ctrl+D family, line move/duplicate/
delete, column selection, syntax selection, replace, go-to-line, references, rename, symbols,
peek, folding, command palette, dedent on `else:`, paste re-indent, occurrence and bracket
highlights, indent guides, semantic colours, keymaps, the phone key row.

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
