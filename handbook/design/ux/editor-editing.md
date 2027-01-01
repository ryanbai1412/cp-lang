# Editing CP Lang: what happens on the next keystroke

| | |
|---|---|
| Kind | Target UX, draft for review · 2026-12-31 |
| Owner | Site · Playground, Practice, Learn and editable examples |
| Reference | [Site R23](../../guidelines/site-checklist.md#siter23-a-site-editor-edits-as-vs-code-does) · [editor contracts](../../../plan/next/design/editor/README.md) |
| Reading guide | [Defaults](#the-default-experience) · [Key conflicts](#who-gets-the-key) · [Typing](#typing-and-indentation) · [Revising](#revising-code) · [Audit and order](#gap-from-today-and-delivery-order) · [Checks](#acceptance) |

## The default experience

You are halfway through a solution. Change a loop into a `map`, split a call over
three lines, add a field to a struct, then undo the last change. You should be
thinking about the algorithm the entire time. You should not have to wait for a
popup to see whether Enter is safe.

**Copy the editor habits people already have.** Use VS Code's editing model,
including the small details: which end of a selection moves, where the cursor
lands after duplicate, what a second Home does, which edits undo together.
Keep browser conventions for the page. Use CP Lang's syntax and resolved types
for the places where a generic editor cannot know the right answer.

**First fix the mistakes that make someone stop typing.** A lost newline, a
dedent that comes back, a popup over the previous argument or a pasted sample
that overwrites a solution matters more than an extra panel. Prefer a predictable
default to another preference. No setup tour, mandatory shortcuts or preset needed.

### What stays on screen

```text
  solution.cp     Saved on this device       Run ⌘↵   Format   …   Settings
  ─────────────────────────────────────────────────────────────────────────
      24    struct State:
      25    │   swaps: Bool
      26    │   add: Int▏
      27
  ─────────────────────────────────────────────────────────────────────────
  1 error · 2 warnings                           Ln 26, Col 13    4 spaces
```

The source owns the space. The example shows the full editor, not a toolbar to
put on every snippet. The faint vertical stroke is an indent guide, not text.
The bottom line is quiet, does not change height, and becomes useful on demand:
click a problem count to visit problems, the position to jump, indentation to
open the relevant setting. A selection shows its length; several cursors show
their count. Never show “Saved” until storage succeeded.

| Surface | Shared behaviour | Deliberate difference |
|---|---|---|
| Playground | Full editing and navigation | Run user's cases; drafts, export, compare and recover |
| Practice / Learn | Same keys, docs and diagnostics | Run examples, never submit for grading as a side effect; keep problem and solution accessible |
| Editable docs example | Same code, help, undo and Find | Small toolbar; only this example runs. Hidden setup is not selectable, editable, copied or a destination for a jump |
| Read-only example / source peek | Select, copy, Find, follow links, scroll, keyboard exit | No completion, mutating commands or editable caret. Explicit **Edit a copy** if available |
| Sample input, expected output, diff | Normal plain-text selection, copy and Find | No code indentation, pairs, snippets or implicit imports; preserve whitespace |

The shared [settings](site-settings.md) default to VS Code keys, four spaces,
13 px, line numbers, no wrap, automatic method parentheses and short parameter
hints on, inlay hints and format-on-save off. Follow the site's theme. A setting
changes the current view in place, without losing selection, focus, folds,
history or scroll. No separate “contest editor” to learn.

**Focus follows intent.** Loading an article never focuses an embedded editor
or opens the phone keyboard. Clicking **Edit** focuses the requested block.
Opening a menu saves the invoking control; closing it restores that control,
not the first editor on the page. When the window loses focus, cancel pending
automatic help, clear modifier previews and preserve ranges. Returning from
the judge should reveal the same line without selecting the entire solution.

## Who gets the key

**One gesture has one owner.** Decide from what the user could see *at keydown*.
A result arriving later cannot take that key. Apply the first relevant rule below.

1. The OS, browser, input method and assistive technology get their reserved
   gestures. While composing text, Enter confirms composition; Escape cancels
   it. Do not pair, accept, format, run, or move the caret mid-composition.
2. The focused control owns its keys. Enter in Find advances; Enter in Rename
   confirms; arrows in a focused card scroll it. A mouse hover or a background
   diagnostic **never** gets focus by appearing.
3. The selected keymap owns its modes. Vim normal mode `d` is not a character;
   Escape in insert mode dismisses transient help and exits insert mode in one
   press. In a focused dialog Escape returns to the previous mode without editing.
4. In editable code, the visible suggestion list, then snippet stops, then
   ordinary editing handle their own keys. A parameter hint, error underline,
   hover or inlay never consumes a printable key. The page gets unhandled keys.

| At the caret | Enter | Tab / Shift+Tab | Escape |
|---|---|---|---|
| Only automatic help, no chosen edit | Newline with indentation | Normal indentation | Dismiss all transient code help |
| Suggestions filtered by typing a prefix, explicitly invoked, or moved in | Accept a meaningful edit; newline if it is a no-op | Accept / go to prior snippet stop if present, otherwise outdent | Close the list and its details; no edit |
| Automatic list after a bare dot, nothing selected deliberately | Newline, never the first arbitrary method | Tab accepts the visible proposal; Shift+Tab does not | Dismiss |
| Snippet, no list | Ordinary newline where allowed | Next / previous stop; last Tab exits after the expansion | Leave stops, keep text |
| Range or multiple selections, no list | Replace each range with its own newline | Indent / outdent touched lines once | Keep primary caret; never delete text |
| Ordinary caret | Split here | Indent to next stop / outdent one level | Arm the keyboard exit: next Tab leaves, Shift+Tab leaves backwards |

Escape in code first clears **all** transient help together, cancels pending
responses and preserves the selection. A second press can exit snippet or
multiple-selection mode. Escape followed immediately by Tab must always offer
a way out of the editor, even when help was open. Show this in keyboard help
and the accessible description. An explicit Tab-moves-focus mode overrides
indentation; do not depend on a timed chord to escape.

### Enter is not a race

The [completion spec](editor-completion.md) owns ranking and call forms. Here
the question is whether accepting the selected row would do anything. Consider
the *whole* proposed change, not whether the label equals the typed word.
`│` below is the caret. Each row starts with the relevant suggestion visible.

| Before | Key | After |
|---|---|---|
| `swaps: Bool│` inside `struct State:` | Enter, type `add: Int` | Two fields on separate lines at the same indent, never `Booladd` |
| `xs.pus│` or `xs.push│` | Enter | `xs.push(│)`; typing `42)` leaves `xs.push(42)│` |
| `xs.sort│` | Enter | `xs.sort()│` if a visible overload takes no required arguments |
| `print(xs.pus│)` | Enter, type `x)` | `print(xs.push(x)│)`; do not steal the outer closer |
| `xs.pus│(42)` | Enter | Complete the name, reuse the call, preserve `42`; no nested `()()` |
| `xs.siz│` with alias `size → len` | Tab | `xs.len│` because `len` is a getter |
| `impl Folds│` with an import still needed | Enter | Keep the name, add `use std.algebra.{Folds}` once. Undo removes just that edit |
| `let f = twic│` | Enter on the function `twice` | `let f = twice│`, still a value |
| `items.│` before suggestions paint | Enter | Newline. A response for the old line cannot insert anything |

Do not accept punctuation as a fuzzy completion. Typing `(` after a fully
written name is ordinary pairing, not an implicit import or a second call.
Explicit **Tab only** makes Enter a newline in code regardless of the list.
With automatic method parentheses disabled the same no-op rule still applies.
If a list refreshes after Down, keep the chosen declaration, not its old row
number. If it disappears, do not silently accept its replacement.

## Typing and indentation

### Pairs, quotes and deletion

| Action | Target |
|---|---|
| Type `(`, `[`, `{`, `"` or a character-literal quote in code | Pair before whitespace, an appropriate closer, a separator or end of line. Before an existing identifier insert just the opener |
| Type a closer | Step over the matching automatically inserted closer at this caret. Otherwise type literally; never search ahead and swallow another delimiter |
| Backspace between an untouched pair | Remove both. Once there is content, ordinary deletion; never erase a user's nonempty argument |
| Select an expression and type an opener | Surround it, keeping the selection inside and preserving direction. Do this independently for disjoint selections |
| Type inside a comment, escaped quote, string or character literal | Literal input, except stepping over its own closing quote. Do not invent pairs in pasted text |
| Type `<`, `>`, `<=`, `>>`, or `=>` | Literal input. No speculative angle pair just because `List<T>` exists |
| Move across emoji, combining marks or a non-ASCII comment | Arrows and deletion respect grapheme boundaries. Compiler offsets never split a displayed character |

Pair markers belong to a particular edit and caret. They move with unrelated
edits and disappear when the closer is replaced. Backspace after an accepted
method with an empty pair behaves like a typed pair. Deleting an opener in a
nonempty call is not permission to delete its closer.

### Enter, Tab and Backspace

Start from the current line's indentation, not the last nonblank line in the
file. Use the language's token boundaries and block structure. Only the new or
explicitly reindented lines change. A parse error elsewhere must not break Enter.

| Situation | Result |
|---|---|
| Block header ending in `:`, arm or lambda ending in `=>` or `⇒` | Add one level, including before a trailing `//` comment. Ignore lookalikes in strings, comments and completed inline bodies |
| `return`, `break`, `continue` completing a statement | Preserve the current level. One Backspace at the next indent exits a level. Do not guess which block the user intends to leave |
| `else:` or `elif` on a newly indented line | Align with the nearest eligible `if` in this chain, not an unrelated preceding block. Do not move existing code because the user typed the prefix `el` |
| `match` with sibling arms, enum with `@tag` | Align siblings; an arrow body is one level deeper. Typing an annotation never cancels the enum's first level |
| Empty `f(│)`, `[│]` or `{│}` + Enter | Split into an indented blank line and aligned closer. Closing on an otherwise empty line aligns to the opener's statement |
| Split after a comma or operator inside a call / list | One continuation level per open construct, not per preceding line. Return to the enclosing level when it closes |
| Blank line after manual outdent, even to zero | Carry the chosen column across further blank lines. Do not leave trailing spaces on the abandoned blank line |
| Backspace in leading spaces | Previous tab stop, including partial indents. At column zero join with the line above. Inside code delete normally |
| Tab with a range ending at column one of the next line | Indent only lines that contain selected text. Shift+Tab reverses it; preserve selection direction and blank lines |
| Type or paste leading whitespace immediately after auto-indent | Do not stack a second copy of indentation. Respect manually typed indentation; reset that intent on a move or a new block |
| Enter in a comment | Continue `///` documentation; continue `//` when splitting comment text. End an empty comment on the next Enter. Do not continue a trailing code comment |

**Worked trace: write a lambda without fighting it.** Start after `=>` below,
press Enter, type the `let` line, press Enter and type the final expression.
The body appears one level in, `map`'s signature is gone, `min(` can still
show its own signature. The closing `)` belongs to the `map` line.

```cp
arr.items.map((i, x) =>
    let d = min(i, x)
    d + 1
)
```

**Worked trace: change your mind.** After `x` in a doubly nested block,
Enter creates eight spaces. Shift+Tab reduces them to four. Enter again,
then `y`: the intervening line is empty and `y` has four spaces. Repeat with
Backspace, at two-space width, and after pasting the original block.

### Paste, cut, copy and drag

- Paste over a selection once. For a whole-line block in leading whitespace,
  rebase its common indent to the insertion level while preserving relative
  offsets, empty lines and internal whitespace. Do not infer a new common indent
  from a partial first line. Mid-expression, in literals, or when unsure, paste
  literally. Provide **Paste as text** for exact insertion. No automatic Format.
- Preserve literal contents, including tabs and trailing spaces. Normalize line
  endings consistently. Pasting C++ never translates it. Diagnostics may offer
  explicit fixes. Undo restores the replaced selection, not just an empty line.
- Copy/Cut without a selection acts on the logical line, including its line
  break where possible. Paste a line copy on its own line, not in the middle
  of an identifier. Handle the final line without adding a phantom blank line.
- Multiple cursors: copy in document order; distribute one clipboard line per
  cursor when counts match, otherwise insert the entire clipboard at each.
  No hidden setup, inlays, gutter marks or folded ellipses in the clipboard.
- Drag a selection with a visible destination; dropping inside it is a no-op.
  An external file drop offers **Open a copy** before replacing dirty work.
  Denied clipboard access leaves source and selection intact and offers manual copy.

## Revising code

### Movement, selection and lines

Use native platform movement, including Mac Option-word and Command-line
boundaries. Shift extends from the original anchor; reverse direction through
that anchor without losing it. Up/Down preserve the desired horizontal column
through short and empty lines; wrapped lines are visual for movement, logical
for line commands. Home toggles between first nonblank and line start. Page
Up/Down retain context, and moving the caret scrolls only enough to reveal it.

| Intent | Default interaction | Detail that matters |
|---|---|---|
| Select a name / line | Double / triple click, or click the line number | `first_ge` is one identifier. Offer subword movement separately. Shift-click extends; gutter drag takes whole lines |
| Select larger / smaller | Expand / Shrink Selection | `i` → `a[i]` → `a[i] + b` → call → statement → enclosing block. Shrink retraces the actual prior selections, including backwards selections |
| Change several spellings | Mod+D repeatedly | First select the word, then add the next occurrence and reveal it. Skip already selected ranges, wrap once. Offer **Skip this match** and **Undo last cursor** |
| Change every textual match | Mod+Shift+L | Word boundaries for a caret, exact substring for an explicit range. Show count; do not imply semantic rename |
| Add carets | Alt/Option-click; Add Cursor Above/Below | Preserve preferred column and primary caret. Combine overlaps once. Shift+Alt/Option-drag makes a rectangle |
| Move / copy lines | Alt/Option+↑↓ / platform Copy Line | Move as one block, or select the new copy in the direction requested. Preserve relative indent. At file edge a move does nothing |
| Delete / join | Mod+Shift+K / Join Lines | Delete only touched lines. Join removes the break and redundant leading indent, not the next token. Never silently join through a line comment |
| Toggle line comments | Mod+/ | One caret: toggle and move to the next logical line at the same column, clamped to its end. Stay on the last line. Selections and multiple cursors toggle in place: insert `// ` at common indent on nonblank lines, or remove one layer if all commented. Mixed selections round-trip. Preserve `///` docs |
| Undo / redo | Mod+Z / platform Redo | Restore ranges, primary caret and useful viewport. Cursor-only changes do not fill text history |

**Worked trace: revise a DP.** Select `dp[i]` in one transition, then press
Mod+D twice. Type `next[i]` once. Undo restores all three ranges. Put the caret on `dp`
and use Rename. The preview includes references to that binding, not a shadowed
local, a comment or the `dp` in `dp2`. These are deliberately different tools.

Multi-cursor edits are atomic. A completion applies to all carets only if the
same replacement is valid at each and any shared import is inserted once.
Otherwise keep ordinary typing available and offer to use one caret. Never
silently edit only the first selection.

### Find, replace and navigation

Find opens inside the focused editor, seeded with a short single-line selection.
Keep the source visible, move the widget if it covers the active hit, show
`3 of 17`, wrap visibly and highlight all matches without changing the file.
Enter / Shift+Enter and F3 / Shift+F3 move through hits. Escape puts focus back
at the chosen match; cancellation before a jump restores the old range and view.

Replace expands the same widget. Offer case, whole word, regex, in-selection,
single replace, Replace All and Alt+Enter to select matches. Show the affected
count **before** Replace All. Invalid patterns are inline errors; zero-width
matches make progress. Preserve the search scope as replacements change length.
Replace All is one undo step. No replace controls in read-only code.

| Command | Target interaction |
|---|---|
| Go to line / column | `42` or `42:7`, one-based. Preview as typed; reject invalid positions. Enter commits, Escape restores scroll and selection |
| Go to symbol | Filter functions, types, members and declarations by name; show parent and line. Preview without recording a jump per key |
| Definition / peek | F12 or Mod-click follows the underlined target. Local jumps reveal folded code; std opens a read-only peek with the exact docs entry. Alt+F12 peeks without moving |
| References / rename | Shift+F12 shows grouped line previews, F2 opens an inline field with use count. Validate names and collisions. No partial rename or blocking native prompt |
| Back / Forward | Retrace committed jumps, including diagnostics and peeks, with selection and scroll. Scrolling or typing alone does not add entries. Map positions through edits |
| Brackets / folding | Highlight the actual pair, indicate unmatched delimiters without colour alone. Jump to match. Fold in gutter or by key; folded text remains searchable, copied and analysed |
| Problems / actions | F8 / Shift+F8 cycle source order; Mod+. opens actions for the caret. Reveal folded targets. No flash of an unrelated diagnostic while results refresh |

If resolution is unavailable, say **Still checking** or **No definition here**.
Never jump to a similarly spelled name. A preview should neither steal the
original editor's undo stack nor turn a mistaken click into a lost draft.

### Format, undo, save and recovery

Format Document is explicit, uses the compiler formatter and one style. A
separate Format Selection is available only where the formatter supports a safe
range. Never format the entire file as a fallback. Keep the caret on its token,
map selections and folds, preserve the first visible line. On invalid input
leave the text alone unless safe partial formatting is supported. Explain why.
No-op format creates no undo entry; feedback belongs near the command.

Group continuous typing naturally. Paste, completion plus import, pair insertion,
snippet expansion, multi-edit, quick fix, Format, Replace All and Rename each
undo as **one** change, separate from preceding typing. Redo restores the exact
outcome, not a fresh compiler calculation. Analysis, Run, focus, theme changes
and hint refreshes never create history. Do not apply a delayed edit to a newer
document or a different example.

Persist drafts separately by problem, example and solution. Reload restores
code and cases; do not promise persistent undo just because the text survived.
When storage is blocked, show **Not saved on this device · Download**. Reset
offers recovery. A conflicting tab, changed starter or incoming share never
silently overwrites local work. Let the user compare or open a copy. Keep
untouched starter text distinct from an intentionally empty solution.

### Run without losing your place

Run captures the source and cases at the moment of the command. Show **Stop**
in place of Run, also available from the command list. Repeating Run while
busy must not start a second copy. Stop keeps partial output labelled
**Stopped**, not Failed. It does not cancel editing or clear previous results.
Editing while a run finishes marks the result as belonging to the earlier
version; a late result cannot replace a newer one. Preserve input focus and
scroll on completion. Bring a failing case into view in the results pane;
jump to source only on request. See [Run and cases](editor-run.md).

## Help that stays out of the way

| Event | What the user sees |
|---|---|
| Start a name | [Suggestions](editor-completion.md) match this syntactic position. `str` at a declaration can offer `struct` without turning the type `Str` into a keyword |
| Type `Int.` or `impl Fold` | Offer actual associated items such as `MAX` when legal, or matching traits such as `Folds` with the import shown. Use compiler facts, not a handwritten list |
| Open a call or type a comma | [Signature help](editor-signature.md) highlights the active parameter when there is one. Automatic help yields as the argument starts or the line changes. Manual help stays available |
| Move through a multiline lambda | No outer call strip; the inner call can show its own. A parameterless `struct State` label alone is not help |
| Rest the pointer over code | [Hover](editor-hover.md) opens after intent, not from a pointer parked before typing. Following a name replaces the card; Back restores its context. Explicit Docs opens full documentation |
| Hold Mod over code | Only resolvable names underline. No hover obscures the target. Releasing the modifier or leaving clears the underline |
| A diagnostic arrives | Underline, gutter and count update without moving text. [Fixes](editor-diagnostics.md) arriving late fill the open card in place. Preview the actual edit |
| Space is tight | Keep caret, active token and current input visible. Completion wins over automatic help. Drop secondary detail, then the automatic strip, before covering source. A focused card can scroll |
| Start typing, scroll away, switch document or dismiss | Cancel stale UI. Moving back to the same coordinates does not resurrect it. A fresh deliberate trigger can reopen it |

**Worked trace: help on demand.** Turn automatic parameter hints off in
Playground. Open a Learn example and type `min(`. Nothing covers the previous
line. Request parameter help, then press Escape while its reply is outstanding.
Finish the call. No delayed strip appears. Turn inlays on, copy the line, paste
into the sample editor: only the program text crosses the clipboard.

## Shortcuts without surprises

`Mod` means Ctrl on Windows/Linux and Command on macOS. `Alt` means Option on
Mac. These are **targets**, not claims that a browser delivers every key.
Show the actual platform binding beside each command in **Editor commands**
and in accessible button labels. Available from the toolbar without a shortcut,
the palette searches both descriptions and aliases such as “duplicate line”,
“outdent”, “jump”, “wrap” and “organize imports”. Do not offer a command that
cannot run without explaining why. A shortcut sheet uses the same command data.

| Command | Windows | Linux | macOS |
|---|---|---|---|
| Add cursor up/down | Ctrl+Alt+↑↓ | Shift+Alt+↑↓ | Cmd+Option+↑↓ |
| Copy line up/down | Shift+Alt+↑↓ | Ctrl+Shift+Alt+↑↓ | Shift+Option+↑↓ |
| Select line | Ctrl+L | Ctrl+L | Cmd+L |
| Expand / shrink selection | Shift+Alt+→ / ← | Shift+Alt+→ / ← | Ctrl+Shift+Cmd+→ / ← |
| Undo last cursor | Ctrl+U | Ctrl+U | Cmd+U |
| Indent / outdent | Ctrl+] / [ | Ctrl+] / [ | Cmd+] / [ |
| Redo | Ctrl+Y | Ctrl+Shift+Z | Cmd+Shift+Z |
| Find / replace | Ctrl+F / Ctrl+H | Ctrl+F / Ctrl+H | Cmd+F / Cmd+Option+F |
| Go to line | Ctrl+G | Ctrl+G | Ctrl+G |
| Symbol | Ctrl+Shift+O | Ctrl+Shift+O | Cmd+Shift+O |
| Jump to bracket | Ctrl+Shift+\\ | Ctrl+Shift+\\ | Cmd+Shift+\\ |
| Fold / unfold | Ctrl+Shift+[ / ] | Ctrl+Shift+[ / ] | Cmd+Option+[ / ] |
| Format | Shift+Alt+F | Shift+Alt+F | Shift+Option+F |
| Suggest / signature | Ctrl+Space / Ctrl+Shift+Space | Ctrl+Space / Ctrl+Shift+Space | Ctrl+Space / Cmd+Shift+Space; keep Ctrl+Shift+Space too |
| Keyboard hover | Ctrl+K Ctrl+I | Ctrl+K Ctrl+I | Cmd+K Cmd+I |
| Editor commands | F1 or Ctrl+Shift+P | F1 or Ctrl+Shift+P | F1 or Cmd+Shift+P |

**Intentional differences from desktop VS Code:**

- Mod+Enter invokes [Run](editor-run.md) in the focused runnable editor;
  Mod+Shift+Enter targets a selected case where supported. Never submit,
  overwrite, or run a different pane. Expose Insert Line Above/Below as
  commands. No dead Run shortcut on a non-runnable surface.
- Keep Shift+Alt+F on Linux too: Ctrl+Shift+I commonly opens browser tools.
  Prefer Go to Line over CodeMirror's Find Next on Ctrl+G in source; Find
  owns next-match keys only while focused.
- In source, Mod+K starts a chord, not a site search. Show valid continuations
  including Mod+I for hover and Mod+S for the shortcut sheet. Escape cancels.
  An unrelated printable key still types. **Search docs for selection** is
  available from the context menu and commands; outside source, Mod+K searches.
- Leave tab/window management, browser zoom, address bar, OS input switching,
  history navigation, and assistive shortcuts alone. No Ctrl+1…9 for solution
  tabs and no hijacking browser Back. Use the gutter or **Select Line** command
  where Mod+L focuses the address bar. Provide visible Back/Forward. Site search
  cannot take a chord mid-edit. Never capture shortcuts globally from text boxes.
- Show browser alternatives when Ctrl+Space, Ctrl+H, Cmd+K, F-keys or another
  combination is consumed. Handle a delivered shortcut only if this surface can
  perform the action. AltGr, dead keys and non-US punctuation must still type.
- Mod+S saves the local draft where supported; if format-on-save is enabled,
  explicitly saving also requests Format. Background draft writes never format.
  Export is separate. No claim of a disk write or cloud sync.

Vim and Emacs are opt-in. Advertise only the commands supported by the selected
adapter, not full desktop emulation. Verify Vim insert/normal/visual, registers,
`.` repeat, search, `ci(`, block selection and undo; `:w` means Save, never Run.
Verify Emacs movement, mark, kill/yank and undo. Show mode and a recovery route
if a keymap fails to load. Switching keymaps cannot drop a typed character.

### Report the state you are looking at

`Shift+Alt+R` (`Shift+Option+R` on Mac) snapshots the editor before focus
moves. Avoid Ctrl and Cmd: either key alone dismisses a hover to preview
definitions. Prefer the open hover, even over a different focused editor.
Show the platform shortcut on toolbar button hover and focus. Never bind
this chord in unrelated text fields.

Show an editable, local report with source, hidden setup, active sample,
selections, open help and its position, completion selection, errors, settings,
browser and loaded build. Only **Copy report link** (Enter in the note)
publishes the edited text and optional note. Explain before publishing that
anyone with the link can read it. Serve the link as plain text, never as a
program. If the clipboard is blocked, select the link for manual copying.
If sharing fails, keep the edits for retry. **Download** stays local.
Escape closes without changing the document. No automatic upload, key log,
other drafts, original share ID, URL parameters, or clipboard reads.

## Reading, touch and failure states

- **Long solutions.** Quiet current line and line number, visible caret over
  every token, selection distinguishable from matches, active bracket pair and
  indent guide. A resolved write differs from a read beyond colour. Whitespace
  is visible on selection; optional render-all and wrap. Tabs display at the
  chosen width. Wrapped lines keep their real line number. A long token scrolls
  inside the editor, not the page. A sticky enclosing function is an option,
  not another permanent bar.
- **Phone and tablet.** No hover dependency. Tap a symbol then **Inspect**,
  leaving long-press to native selection. Above the keyboard offer Tab, outdent,
  paired delimiters, `:`, `=>`, arrows and Undo via a compact scrollable row.
  Do not hide the caret behind that row or the keyboard. Rotate, dismiss and
  resume without resetting the selection. External keyboards use desktop rules.
- **Keyboard and screen reader.** Name each editor and its purpose; expose
  focus, selection, menu position, active parameter, problem location and run
  result. Announce changed state once, not every keystroke. Offer a plain text
  path to hints and errors. Visible focus at 200% zoom, both themes, reduced
  motion and forced colours; never require a mouse, colour or animation.
- **Slow worker, offline or broken program.** Typing, undo, selection, pairs,
  clipboard and Find remain local. Show checking progress once, not in a
  completion row Enter can accept. Keep diagnostics tied to a revision. On
  failure offer Retry, preserving source, cases, selection and scroll.
- **Large paste.** Accept text first. Defer expensive decorations and analysis,
  making degraded features explicit. If input looks like sample data offer
  “Move to input” with undo; never move it automatically. A single enormous
  line and a 5,000-line program are separate stress cases.

## Gap from today and delivery order

Audit at main `a41640c6a4` (2026-12-31), not a claim about deployed builds.
**Exercised** means a specific regression case exists and ran in this pass.
**Wired** means source or the installed keymap contains a path, not that its
platform, interactions or edge cases pass. **Gap** is a missing behaviour or a
known mismatch. Verify before adding a second binding.

| Priority | Evidence and next work | Exit condition |
|---|---|---|
| P0 · keep typing | **Exercised:** `Bool` newline, method calls, arrows, dedent, `@tag`, Escape, selection wrapping, undo on Format/import. **Gap:** exact no-op among multiple proposals, untouched menu, stale replies competing for a key | Replay the same traces cold, warm and with delayed replies; identical text and caret |
| P0 · predictable indentation | **Wired:** block indentation, typed whitespace, pairs, indent-on-input. **Verify:** split pairs, nested continuations, `else`, tab stops, partial paste, comments, Unicode | Type, paste and revise the same nested program; no doubled indent or changed literal |
| P0 · discover what is legal | **Reproduced:** `impl Fold` misses `Folds` until imported. **Reported:** `Int.` lacks `MAX`; `str` lacks `struct`. Distinguish unavailable compiler facts from presentation gaps | Positive and negative cases by syntax context, exact imports, undo; no guessing names in the web layer |
| P0 · protect work | **Wired:** draft tests, local history during editing, keymap fallback. **Verify:** selection after external edits, quota, reload, simultaneous tabs, IME, keyboard exit | Recovery tests never lose an intentional edit or run the wrong solution |
| P1 · everyday shortcuts | **Wired:** CodeMirror already supplies Mod+D, select-all matches, line moves/copies/deletion, matching brackets, Find and multiple cursors. **Gap:** Go to Line uses Mod+Alt+G, Linux line bindings differ; platform parity unverified | Run the command matrix in real browsers; fix conflicts, not the entire keymap |
| P1 · navigate and revise | **Wired:** F12, Shift+F12, outline, folds, semantic marks, F2 via native prompt, quick fixes. **Gap:** inline rename, reversible jumps, a discoverable commands surface | Find, edit, preview, cancel, return and undo without a focus or scroll jump |
| P1 · see the code | **Wired:** line numbers, bracket and selection matches, grammar and semantic colour, wrap and settings. **Verify:** overlap, accessibility and mobile keyboard geometry | Desktop, phone, zoom and non-pointer checks below |
| P2 · longer sessions | Compare previous runs, templates, named solutions, snippet library, optional sticky context and focus mode | Separate designs with storage and recovery tests; no dependency for P0/P1 |

### Boundaries for later work

Keep the earlier contest-workspace goals: named solutions with independent
source, cases and undo (E9); Run snapshots labelled with result and a diff
before restore (E10); verified refactors such as extract variable, change
parameter or wrap in a multitest loop (E11). Templates, personal snippets,
opening files, sample import and persistent undo need scope, retention and
privacy decisions. Do not silently send source away or build a project IDE
to fix a keystroke. No new language semantics to make an editor demonstration work.

### Where each decision belongs

Use the browser for composition, clipboard permissions, focus and reserved
keys. Reuse CodeMirror's selection, history, pairing, search and line commands
where they meet the contract. One command definition supplies the action,
enabled state, shortcut and visible label. The shared editor owns ordering
and presentation; the enclosing surface supplies capabilities such as Run.
Use the existing lexer for tokens, syntax for structure, the compiler and LSP
for names, call shapes, safe edits and locations. Never reverse-engineer a
signature, translated tooltip or diagnostic sentence to decide an edit.

## Acceptance

Each proposed check below is a requirement, **not** a statement of passing
coverage. Add a focused failure before fixing a behaviour. For key sequences
record the initial text, all ranges and direction, focus, settings, keys,
result, scroll anchor and state after Undo/Redo. Assert the *next* typed
character lands correctly, not just that a menu disappeared.

| Rule | Check |
|---|---|
| E1 · command parity | Extend `web/tests/editor-parity.mjs` with the traces above, both directions and file boundaries. Test typing separately from paste. Run relevant rows in each keymap |
| E2 · ownership | Repeat Enter, Escape, Tab, Run and Find with focus in source, popup, sample, read-only peek and outside. No double action, accidental browser navigation or dead key |
| E3 · indentation | `indent.test.ts` plus real keys for nested and broken programs, comments, blank lines, mixed whitespace and widths 2/4/8. Preserve manual choices even when Format would differ |
| E4 · transactional edits | Format twice, undo once; exercise no-op, stale result, imported completion, replace all and multiple cursors. Assert source, selections and history |
| E5–E6 · visual clarity | Grammar parity with docs; snapshots at 390 and 1280 px, light/dark and zoom. Check caret, focus, marks, long cost formulas, no popup over input. Verify keyboard and contrast manually too |
| E7 · compiler agreement | API fixtures plus `intelligence.mjs`: same-name declarations, shadowing, aliases, invalid source and hidden example prefix. Compare hover, jump, rename, imports and actual applied text |
| E8 · discovery | Every advertised command has a working keyboard or visible route and an accurate active-keymap label. Detect duplicate bindings in overlapping contexts |
| E9–E11 · workspace extensions | Before release, exercise isolated histories and interrupted restores; compile before/after refactor fixtures and compare program output |
| E12 · access and recovery | Keyboard-only round trip including Escape then Tab, real IME and screen reader, touch device and external keyboard. Extend `drafts.mjs` with blocked storage, conflict and reset |
| E13 · responsiveness | Follow [site budgets](site-quality.md). Measure key-to-paint separately from compiler response. Target no input-blocking task over 100 ms on a 1 MB paste. Capture traces under load, not only averages |

Run the ordinary suite on its supported browser. Before claiming parity, check
Windows and Linux, Safari on Mac and a real touch keyboard; synthetic key events
cannot establish OS shortcut delivery or IME behaviour. Record unsupported
combinations and the fallback instead of marking a skipped case green.

## Prior art and decisions

- [VS Code default keybindings](https://code.visualstudio.com/docs/reference/default-keybindings)
  and [IntelliSense](https://code.visualstudio.com/docs/editing/intellisense):
  the baseline for commands, platform differences and deliberate acceptance.
- [IntelliJ editing](https://www.jetbrains.com/help/idea/working-with-source-code.html):
  grow a selection by meaning and shrink back, rather than selecting arbitrary punctuation.
- CodeMirror's “Tab handling” example and
  [WCAG keyboard exit](https://www.w3.org/WAI/WCAG22/Understanding/no-keyboard-trap.html):
  indentation cannot trap focus. [WCAG hover and focus](https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus.html):
  help must be dismissible, hoverable and persistent while in use.

**Review questions, not blockers for the audit:** should a manually invoked
completion ever accept on punctuation, and should cross-reload history be
opt-in? Proposed defaults: no implicit punctuation edits and local drafts
without a durable history of every keystroke.

## Changes

- 2026-12-31: expanded the parity checklist into an interaction contract,
  separated observed behaviour from targets and retained the longer contest
  workflows as later work.
