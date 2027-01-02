# Key cases: design

> Status: first shared fixtures and runners below. Part of [README.md](README.md).
> The target behaviour of each key is
> `handbook/design/ux/editor-editing.md`; this document is how that behaviour is tested.
> Sections 1 to 8 are the design; section 9 is the guide for building it.

## Running the shared suite

`tests/keys/edit.keys` holds short named cases. Separate them with blank lines. Start and
then blocks must each have exactly one caret. The parser in `tests/keys/cases.cjs`
removes exactly four spaces from each content line, not indentation from the source.
It also expands the pair rules across delimiter, context and operation.
For Enter, `corpusCases()` selects adjacent lines in three solutions. Each
block opener has an end-of-line case, a split before the existing body and
a commented-out control. A missing header or changed indentation fails
generation. The milestone gate compares the exact list of passing cell IDs
from each runner, including duplicates, with the fixture list. Write
expectations from the editing handbook; do not regenerate them from editor output.

1. Run `pnpm --dir web exec vitest run components/editor/keys.test.ts --coverage.enabled=false`
   for the parser round trip, rejection probes and actual CodeMirror state commands.
2. Run the site suite's `editor-parity` shard for real keystrokes (or, against
   the running site, `node web/tests/editor-parity.mjs --keys-only`). It checks text,
   selection and unexpected completion popups in the playground. Keep the older rows
   covering selections, undo and multicursor that the simple file format cannot express.
3. Run `CP_TEST='shared key' npm --prefix editors/vscode run test:integration` in a desktop environment
   for extension-host commands against the same expectations. This verifies resulting
   text and caret, not OS key bindings or visible popup state.

The grammar currently accepts Enter, Backspace and single-character keys with
`popup: none`. Features below beyond those are design targets, not claimed coverage.

## 1. The claim this checker exists to make

> Every key does the written thing in every context, and the three places it runs (the
> fast runner, the playground in a browser, VS Code) agree.

The session checker plays whole solves against the compiler's editor interface. It cannot
see a key binding, a popup that swallows Enter, focus, or a bracket the editor inserted by
itself. Those live in the editors. A key case is the smallest test that reaches them: a
few keys, one context, an exact result.

## 2. The case

One case is one text file, readable in ten seconds.

```text
# tests/keys/enter/after-block-opener.keys
# Enter after a line that opens a block indents one level.
cell: Enter / block-opener / end-of-line
rule: indent.block
start:
    fn solve(n: Int):‸
keys: Enter
then:
    fn solve(n: Int):
        ‸
popup: none
```

| Field | Meaning |
|---|---|
| `cell` | key / context / position: the grid cell this case belongs to (section 3) |
| `rule` | the id of the editing rule that says what is right (section 4), or `undecided` |
| `start`, `then` | buffer text, indented four spaces in the file; `‸` (U+2038) is the caret, `‸…‸` a selection with the moving end marked `‸>` |
| `keys` | space-separated: named keys (`Enter`, `Tab`, `Backspace`, `Escape`, `Left`, `Mod+/`, `Mod+Z`), `"text"` typed character by character, `paste:"text"`, `wait:300` (milliseconds, only where a popup delay matters) |
| `popup` | `none`, or `completion: first=NAME`, `completion: has=NAME`, `signature: active=N`, `hover` |
| `after` (optional) | more `keys:` / `then:` pairs, for sequences such as "accept, then type `(`" |
| `status` (optional) | `unreviewed` (generated, no person has looked), absent when reviewed |
| `runs` (optional) | `text`, `browser`, `vscode`; default all that support the keys used |

`Mod` is Control or Command by platform. The caret mark is the one the cursor cases
already use (`tests/editor/<feature>/*.cp`).

## 3. The grid

Cases are generated over **key by context by position**, so "every key in every context"
is a table with named empty cells.

**Keys** (closed list, from `editor-editing.md` and the editors' keymaps): Enter, Tab,
Shift+Tab, Backspace, Delete, each opener `( [ {` and closer `) ] }`, each quote, `.`,
`:`, `,`, `=`, space, Escape, arrows and Enter/Tab with a popup open, accept completion,
undo, redo, toggle comment, paste, select-all then type, indent and dedent selection.

**Contexts** (from the grammar inventory in [README.md](README.md)): line that opens a
block, inside a block body, call arguments, a chain (`a.b().‸.c()`), lambda body, match
arm, type position, string, string hole, comment, decorator, `use` line, empty line,
empty file, last line of file.

**Position:** start of line, inside a token, between tokens, end of line, with a
selection, before an auto-inserted closer.

Not every combination means something. The generator lists the ones it skips and why.

## 4. Where the expected result comes from

The hard part of generating key cases is the `then:` half. Four sources, in order of
trust:

1. **An editing rule.** A small table, separate from the editors' code, one row per
   behaviour: id, plain statement, and a pure function from (text, caret, key) to (text,
   caret). Examples: `indent.block` "Enter after a block opener indents one level";
   `pair.over` "typing a closer over an auto-inserted closer steps over it";
   `pair.delete` "Backspace between an empty pair removes both". The table is the
   specification; `editor-editing.md` is its prose. A cell with no rule is `undecided`
   and is listed for Ryan.
2. **A session's final program.** A stretch of a session ([sessions.md](sessions.md)) is
   a key case whose `then:` is known, because the session knows the text it is heading
   for.
3. **A person.** Reports and hand-written cases.
4. **A recording.** What the editor did, approved by a person as right.

A generated case starts `status: unreviewed`. Review is per cell: look at a sample, remove
the status. After that, a changed `then:` is a diff to approve, never a silent update.

## 5. Where cases come from

| Source | Gives | Expected from |
|---|---|---|
| The grid | one case per meaningful cell, several start texts each, cut from real solutions | editing rules |
| Session slices | sequences that happen while really writing; every session failure, shrunk to the shortest key list that still fails | the session |
| Reports | each becomes a case, then its cell; a new cell adds a grid row, so its neighbours get tested too | a person |
| Recordings (if allowed) | real key streams | a person |
| `editor-editing.md` acceptance rows E1 to E13 | the traces that document names | that document |

## 6. Three runners, one answer

| Runner | Drives | Speed | Runs |
|---|---|---|---|
| Text | the editing rules and the compiler's editor interface, no editor | thousands per second | every case, every commit |
| Browser | the playground's editor with real key events (Playwright) | a few per second | a sample per cell and every named case, before deploy |
| VS Code | the extension in a real VS Code | slower | the same sample, nightly |

Two checks come from running a case in more than one place:

- each runner's result equals `then:` and `popup:`;
- **the runners agree with each other.** A case that passes in text and fails in the
  browser means the editor does not implement the rule. That difference is the reason
  this checker exists, so it is reported as its own group.

## 7. Scores and release thresholds

| Number | Release **[default]** |
|---|---|
| Cells with a rule (not `undecided`) | 100% of meaningful cells |
| Cells with at least 3 cases | 100% |
| Cases passing, text runner | 100% |
| Cases passing, browser and VS Code samples | 100% of reviewed cases |
| Runner disagreements | 0 |
| Cases still `unreviewed` | 0 in cells Ryan has marked as mattering; counted elsewhere |

## 8. What this checker cannot tell us

- Whether what is on screen **looks** right (popup position, flicker, colour). Screenshots
  and a person.
- OS shortcut delivery, IME, screen readers, touch keyboards: synthetic key events do not
  establish them (`editor-editing.md` says the same).
- Key habits nobody has reported or recorded.
- Whether the completion list is well ordered beyond the entries a case names; that is the
  session checker's rate.

## 9. Building it

Read [README.md](README.md) "Rules for whoever builds these" first.

### 9.1 Where things are

| Thing | Path | Exists |
|---|---|---|
| Target behaviour, rules E1 to E13 | `handbook/design/ux/editor-editing.md` | yes |
| Playground editor (CodeMirror) | `web/components/editor/code-editor.tsx`, `cp-language.ts`, `indent.ts` | yes |
| Indentation unit tests | `web/components/editor/indent.test.ts` | yes |
| Browser key tests, written as code rows `row(name, source, keys, want)` | `web/tests/editor-parity.mjs` (about 366 lines) | yes |
| Browser helpers | `web/tests/browser.mjs` | yes |
| VS Code bracket and indent config | `editors/vscode/language-configuration.json` | yes |
| VS Code integration tests | `editors/vscode/test/integration/suite.ts` | yes |
| Case files | `tests/keys/<key>/<name>.keys` | no |
| Editing rule table | proposed: `web/components/editor/rules.ts`, mirrored for the text runner | no |

The rows in `editor-parity.mjs` are key cases already, written as JavaScript. They are the
first cases to convert, and they show how keys are sent to the page.

### 9.2 Work items, in order

**K1. The file format and a parser.** Parse a `.keys` file into a structure; print it
back identically.
*Done when:* round trip is byte-exact on ten hand-written cases, and a malformed file
fails with its line number.

**K2. The browser runner.** A script beside `editor-parity.mjs` that, for each case, sets
the text and caret, sends the keys, and reads back text, caret and popup. Reading the
caret: use the editor's selection through `page.evaluate`, not the DOM.
*Done when:* the existing rows of `editor-parity.mjs` that are pure text-in, keys,
text-out are moved into `.keys` files and pass; the script is registered in
`tests/suites.toml`.

**K3. The editing rule table and the text runner.** Start with indentation and pairs,
which `indent.ts` and the CodeMirror bracket extension already implement. Write each rule
as data plus a pure function. The text runner applies rules to `start:` and compares with
`then:`. Popup lines are answered by `cpl_api` (`complete`, `signature_at`).
*Done when:* every converted case passes in both runners, and a deliberately wrong rule
makes the agreement check fail.

**K4. The grid generator.** For each key, context and position: find places in sampled
solutions that match (use the syntax tree), cut a start text of at most about 15 lines
around it, apply the rule to get `then:`, write the case with `status: unreviewed`.
*Done when:* the report lists every cell as decided or undecided, covered or empty, and
Ryan has a list of undecided cells with one example each.

**K5. Session slices.** When the session checker saves a failing session, also emit it as
a `.keys` case (a session path is already a key list).
*Done when:* the chain-insert report (`r/cSQUr8XWhQ`) exists as a key case.

**K6. The VS Code runner,** on the pattern of `suite.ts`.

**K7. Review flow.** A command that prints the unreviewed cases of one cell side by side,
and one that clears the status. Changed expectations show in review as a diff of `.keys`
files.

### 9.3 Traps

- **`page.keyboard.type` and `insertText` differ.** `type` sends key events, so the editor
  auto-closes brackets; `insertText` does not. Use `type` for `keys:`, `insertText` only
  to set `start:`.
- **Timers.** Completion and hover open after a delay. Wait for the popup element, with a
  timeout; never sleep a fixed time. `showError` in `editor-parity.mjs` shows the pattern
  and a comment on why polling with hover restarts the timer.
- **Mod.** Use Playwright's `ControlOrMeta`. A case that depends on the platform says so
  in `runs`.
- **Trailing whitespace.** The existing rows compare with `trimEnd()`. Caret cases cannot:
  the caret may sit after spaces. Compare exactly, and show whitespace visibly in a
  failure message.
- **A text-runner pass proves little alone.** The rule table and the text runner are the
  same code. Only agreement with a real editor is evidence.
- **Do not generate ten thousand browser cases.** The browser sample is one to three per
  cell, chosen by hash, plus all named cases.

### 9.4 What to ask Ryan

Each undecided cell, in batches: the start text, the key, and two candidate results.
Whether recording his own editing sessions is acceptable.
