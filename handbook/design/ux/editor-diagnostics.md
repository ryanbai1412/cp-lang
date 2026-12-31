# Diagnostics and quick fixes

| | |
|---|---|
| Kind | Design (target) |
| Owner | diag, site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Semantics | wording rules: `handbook/guidelines/errors.md` and `errors-checklist.md`; what the editor reports: `plan/next/design/editor/features/diagnostics.md`. This is how an error is *experienced*: where it shows, how it reads, how it gets fixed |

An error is the moment a learner is most likely to give up, and the moment a contestant loses
the most time. It is also the best teaching moment the language has: the user has just shown
exactly what they believe. A good error treats their attempt as a reasonable guess, says what
CP Lang does instead, and fixes it in one keystroke.

## What good looks like

A C++ contestant writes `print(r.dist[t])`. A squiggle appears under `r.dist[t]` within a
quarter second. They hover it (or press F8) and read:

```text
✗ r.dist[t] may be None (t unreachable), and print needs a value              E0606
  r.dist[t] is ?Int: Some(distance) or None

  Fix   r.dist[t] ?? -1        print -1 when unreachable          ⏎ Ctrl+.
        r.dist[t]!             you know it's reachable; traps if not
        if let d = r.dist[t]:  handle the two cases
  Why?  optionals in 30 seconds ↗
```

They press Ctrl+. and Enter. Three seconds, and they now know `??`. Today the same mistake
says "`?Int` does not implement `Show`", which is true, names a trait they have never seen, and
offers nothing.

## Who meets an error, and what they are asking

| Moment | The question | What must be true |
|---|---|---|
| Typing, mid-line | (nothing yet) | no error for code that is merely unfinished |
| Just finished a line | "is that right?" | squiggle within 250 ms, on the token to change |
| Looking at a squiggle | "what's wrong, in my terms?" | one sentence about *their* value, not a rule |
| Wanting it gone | "what do I write?" | one or more concrete fixes, applied by a key |
| Not understanding the concept | "why does this language do that?" | a 30-second explanation one click away |
| Pressed Run with errors | "which one first?" | errors listed in order, first one focused |
| Runtime trap or wrong answer | "which line, with what values?" | the line, the values, a link into the code |
| Habit from C++/Java/Python | "why isn't `a.size()` there?" | the error names the habit and our form |

## Design principles

1. **Situation, then rule.** Lead with what is true of the user's value ("`r.dist[t]` may be
   None"), then the consequence. Trait and rule names appear last, greyed, for searching.
2. **Every error offers a way out**: a fix, several fixes, or the one question to answer.
   "Does not implement X" alone is never the message.
3. **One problem at a time** (errors/R1): no cascades; fixing the first error never reveals
   five that were hidden by design.
4. **Quiet while typing.** Unfinished code (an open bracket, a `.` with nothing after) is not
   an error until the user moves on. Errors do not jump around as characters are typed.
5. **Same words everywhere** (editor.md "One answer"): squiggle hover, problems list, Run
   output, CLI, the error page.
6. **Teach once.** The "Why?" link goes to a short page with the smallest example. The message
   itself stays short enough to read mid-contest.

## Anatomy

**In the buffer.** A wavy underline on the token to change (errors/R2): red for errors, amber
for warnings, grey dots for hints. A marker in the gutter and on the scrollbar. The line
is not tinted. When a fix exists, a small lightbulb sits in the gutter on the caret's line.

**The error card** (hover on a squiggle, or F8). The same card as hover (`editor-hover.md`
example 12), with the error block first:

```text
┌───────────────────────────────────────────────────────────────────────────┐
│ ✗ <situation sentence>                                             E0606  │  what is true + consequence
│   <the value and its type, as written, one line>                          │  the evidence
│   <a second span, if the cause is elsewhere: "declared here, line 4">     │  click to jump
│                                                                           │
│   Fix   <code after the fix>     <when to pick it>            ⏎ Ctrl+.    │  1-3 fixes, safest first
│   Why?  <concept> ↗                                                       │  guide or error page
├───────────────────────────────────────────────────────────────────────────┤
│ <the hover card for the name under the cursor>                            │
└───────────────────────────────────────────────────────────────────────────┘
```

Code in the card is coloured. A fix row shows the code *after* the fix, not a description of
the edit; hovering a fix row previews the diff in the buffer.

**The problems strip.** Below the editor, one line per problem: `✗ 12:7 r.dist[t] may be None
… [Fix]`. Click jumps; the first error is selected after Run. With no problems the strip is a
single muted "No problems". It is the same list `cpl check` prints.

**Run with errors.** Run does not show a wall of text: the output panel shows the first error
as the card above, "and 2 more" linking to the strip. Fixing and pressing Run again is the
loop.

**Runtime traps** (in the output panel):

```text
✗ trap at line 14: index 5 is outside 0..5                              R0101
    14 │ cnt[a[i]] += 1
       │     ^^^^ a[i] = 5, cnt has indices 0..5 (n = 5)
  Likely  values are 1-based: read them as  read<[n](1..=n)>()  or use  cnt[a[i] - 1]
  on test 2 (input line 2)                                  [Show input] [Step to here]
```

The line is a link; the values of the names on that line are shown; when the trap matches a
known pattern (off by one, 1-based input, overflow, empty `max`) the likely cause is named.

## Worked examples

The patterns below cover the common errors. The codes shown are placeholders for layout; the
registry's real code goes there. Each is a rule a new error code can follow, and
each has goldens.

### 1. A value in the wrong shape (optional, the largest class)

Above. The same pattern covers `xs.max()` on a maybe-empty list, `m[k]` on a map,
`s.first_ge(x)`: the message names when it is None in *this* API's terms ("the list is empty",
"no element ≥ x"), from the std `empty:` fact.

### 2. A foreign habit

```text
✗ CP Lang gets a length with .len, no parentheses                       E0310
    a.size()
      ^^^^
  Fix   a.len                                                      ⏎ Ctrl+.
```
```text
✗ CP Lang loops over a range                                            E0101
    for (int i = 0; i < n; i++)
  Fix   for i in 0..n:                                             ⏎ Ctrl+.
  Why?  loops, coming from C++ ↗
```

Covers `push_back`, `x++`, `vector<int> a(n)`, `cin >> n`, `len(a)`, `range(n)`, `a[-1]`,
`and`/`&&`, `{}` blocks, `;`. The habits corpus (below) is the list.

### 3. A field used as a method, a method as a field

```text
✗ dist is a field of Paths, not a method: index it                      E0320
  Fix   r.dist[t]                                                  ⏎ Ctrl+.
```

### 4. A name that doesn't exist

```text
✗ no `max_by` on List<Int>                                              E0305
  Did you mean   argmax(key)   index of the largest by key
                 max()         the largest value
                 max_by is spelled  xs.max(by: key)
```

Suggestions are ranked by shared words and by what fits the expected type, each with its
gloss (`editor-completion.md`), never an alphabetical dump.

### 5. A bound the user can't see

```text
✗ dijkstra needs weighted arcs, but g's arcs have no weight             E0402
    g is [V]List<V>
  Fix   bfs(g, from: [s])                     unweighted shortest paths
        build g with Graph.directed(es) over (u:, v:, w:) edges
  (dijkstra's g: G where G: WeightedNext<V, W>)
```

The trait is the last, grey line. The first line says it in graph words, from a
`needs:` phrase on the bound ("weighted arcs").

### 6. Two types that don't match

```text
✗ this is Int, but ans is Mod                                           E0302
    ans = ans + cnt[i]
                ^^^^^^ Int
    ans: Mod<998244353> was declared on line 3
  Fix   ans + Mod(cnt[i])                                          ⏎ Ctrl+.
```

Both sides are shown with where each came from; the expected side links to its declaration.

### 7. Mutating a `let`

```text
✗ x was declared with let, so it can't change                          E0410
  Fix   var x = 0      (line 3)                                    ⏎ Ctrl+.
```

The fix edits the declaration line, shown in the preview.

### 8. An index of the wrong space

```text
✗ cnt is indexed by V, and i is an Int                                  E0330
  Fix   cnt[V(i)]        checks i is in 0..n, traps otherwise
        for v in V: …    loop over V directly (line 9)
  Why?  index spaces ↗
```

### 9. Ownership: a moved or lent value

Says what happened in two labelled spans ("moved here", "used here"), and offers `.clone()`
with its cost ("copies n items") or the borrow form. The cost in the fix row is the point.

### 10. A missing import

```text
✗ two_color isn't in scope                                             E0201
  Fix   use std.graph.{two_color}                                  ⏎ Ctrl+.
```

### 11. A warning that is really a bug

```text
⚠ this loop calls xs.contains(x), which is O(n): O(n²) in total        W0801
  Fix   let seen = Set.of(xs)  …  seen.contains(x)
```

Cost lints are how "costs are visible" reaches the editor. Amber, never blocking.

### 12. Wrong answer and time limit (not compile errors, same surface)

Covered in `editor-run.md`: a failed case shows a diff; a time limit shows the hottest line
when known.

## Behaviour

| Action | Result |
|---|---|
| Stop typing 250 ms / leave the line | diagnostics update; the token being typed is exempt until then |
| F8 / Shift+F8 | next / previous problem, opens its card |
| Ctrl+. on a problem | fix menu; Enter applies the first |
| Hover a fix | diff preview in the buffer |
| Apply a fix | one undo step; the caret lands where typing continues |
| Click "Why?" | docs side panel (`editor-hover.md` interaction) |
| Click a secondary span | jump there, with a visible [Back command](editor-editing.md#find-replace-and-navigation); leave browser history keys alone |
| Run with errors | first error card in the output panel; Run stays enabled |
| "Fix all like this" | offered when ≥ 3 problems share a safe fix (e.g. `.size()` → `.len`) |

## States

| State | What shows |
|---|---|
| Unfinished code | nothing on the unfinished token; the rest of the file still checked |
| File doesn't parse | syntax errors only, in order; later items still checked where possible |
| An error in std reached from user code | points at the user's call (errors/R3) |
| Internal compiler error | "CP Lang hit a bug on this line", a Report link with the program attached, and the rest of the file still analysed; never `E9999` at line 1 |
| Checker still running | previous squiggles stay, greyed, then update; no flash of zero errors |
| Many errors (> 20) | first 20 and "fix the first ones first" |
| Narrow window | cards as bottom sheets; the strip collapses to a count |

## The error page (`/errors/E0606`)

Each code has a page with, in order: the one-sentence meaning; the smallest program that
triggers it, runnable, with the message it produces; each fix applied, runnable; why the
language has this rule (three sentences); what C++, Java and Python do instead; related errors.
It is generated from the same registry and goldens as the message.

## Where each part comes from

| Part | Source | Exists today? |
|---|---|---|
| message, spans, code | diagnostics registry | yes |
| situation wording per API ("no element ≥ x") | std `empty:` / `traps:` facts | facts exist, **not** used in messages |
| fixes | `EditSet` on the diagnostic | for some codes; coverage unmeasured |
| "when to pick it" per fix | a phrase on the fix | **no** |
| habit recognition | habits diagnostics | some; no corpus |
| bound phrase ("weighted arcs") | a `needs:` phrase on the trait | **no** |
| trap values and likely cause | runtime + a pattern table | line only |
| error page parts | registry + goldens | pages exist, thin |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| D1 | The top 50 codes by frequency each have a golden with ≥ 1 fix that applies cleanly | `test.fix-applies` + a frequency list from playground and corpus |
| D2 | No message's first line names a trait or an internal rule | lint over the registry: first line has no `implement`, no CamelCase trait name |
| D3 | Every optional-in-value-position error offers `??`, `!`, `if let` | goldens over `print`, arithmetic, index, argument |
| D4 | Every row of the habits corpus (~500 C++/Java/Python lines) gets an error naming our form, with a fix | new suite `tests/habits/` |
| D5 | Unknown-name errors list ≤ 5 suggestions, related first, each with a gloss | goldens (exists for ranking) |
| D6 | A bound error says the need in plain words before the trait | goldens per std trait used as a bound |
| D7 | No cascades | `metric.diag-cascade` (exists) |
| D8 | Same text in CLI, editor, playground | `api.diag-same-as-program` (exists) |
| D9 | No diagnostic on the token being typed; no flash to zero | browser test typing through a line |
| D10 | Every code has a page with a runnable trigger and each fix | `diag.code-pages` extended |
| D11 | A trap shows the line as a link and the values on it | browser test + CLI golden |
| D12 | No `E9999` reaches a user without a report link; none at line 1 | corpus sweep |
| D13 | Keys: F8, Ctrl+., preview, one-step undo | `editor-parity.mjs` |
| D14 | Error-to-fix rate: the share of errors whose next edit removes them, per code | playground metric (needs Ryan's yes to logging), reviewed each polish pass |

## Prior art: what we take, what we leave

- **Elm**: situation-first wording, the fix written out, a friendly second person. Taken, kept
  shorter: a contestant reads under time pressure.
- **Rust**: labelled primary and secondary spans, machine-applicable suggestions,
  `--explain` pages. Taken. Left: multi-paragraph notes in the message itself.
- **TypeScript / VS Code**: Ctrl+. quick fixes, F8 navigation, "fix all". Taken as-is, so
  muscle memory works.
- **IntelliJ**: fix preview before applying. Taken.
- **Clang**: fix-it hints for typos. Taken ("did you mean").
- **Python 3.11+**: carets on the exact sub-expression in a traceback. Taken for traps.
- **Left out**: auto-applying fixes while typing; AI-generated explanations.

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What the surface must do |
|---|---|---|
| **A wall of errors after a paste** | the user pastes a C++ or half-ported solution: 40 errors | group by cause ("12 × `a.size()` → `a.len`"), one **Fix all** per group, and a first line "start here"; never 40 equal squiggles |
| **The first error ever** | minute three of the tour | the card is self-explanatory with no jargon; a one-time hint shows that Ctrl+. applies the fix |
| **The same mistake again** | third optional error in ten minutes | the card adds "you've met this 3 times: the 30-second guide ↗"; repeated errors are the signal that a concept didn't land |
| **An error far from its cause** | the user changed a function's parameter; six callers break | the callers' errors say "since your change on line 12" and group under it, with "update all callers" when mechanical |
| **The compiler's own failure** | an internal error (E9999) | say plainly it is our bug, not theirs; show the smallest known workaround if any; one click files a report with the program attached; never a meaningless location at line 1 |
| **Under time pressure** | minute 80 of a contest | compact cards: message, fix, nothing else (the Contest preset); F8 jumps to the next, Ctrl+. fixes |
| **Asking for help** | posting to a friend or Discord | "Copy as text" gives the error, the code frame and the version; Share includes the diagnostics |
| **Input that ends early or doesn't parse** | `read<Int>()` meets "abc" or end of input | a runtime card that shows the input position, what was expected and what was there |
| **Wrong answer, no error** | compiles, sample differs | the failing case's diff links to tools, not messages: stress against a brute, print lens, last-run values in hover (`editor-run.md`, `editor-hover.md`) |
| **Too slow** | time limit on the big case | a per-line hot count from the run ("this line ran 4·10⁹ times") and the cost lint that predicted it |
| **Screen reader or keyboard only** | | errors are announced, reachable by F8, and the fix menu is fully operable |

### Further improvements

1. **One error is "first".** The list orders by cause, not position; the earliest cause is
   labelled "fix this first", and errors likely to vanish with it are dimmed.
2. **Type differences are shown as a diff**: in a long type, only the differing part is
   highlighted, side by side.
3. **Stale marks, not flicker.** While the user types, existing squiggles stay, greyed, until
   the next analysis; a new error appears only after a pause on a line the caret has left.
4. **Inline message option** ("error lens"): the first line of the message at the end of the
   offending line, a setting, on by default for learners.
5. **Preview before applying**: every fix shows the edit as a diff on hover; Fix all shows the
   count and can be undone in one step.
6. **Lints that matter in contests**, as warnings with fixes: unused variable from a typo,
   shadowed name, an `Int` product that can exceed its range, a linear call inside a loop,
   reading a value never used.
7. **Each error knows its concept**: every code maps to one concept guide (optionals, index
   spaces, ownership, …), so help converges on a small set of pages a learner reads once.
8. **A learner-error corpus**: every confusing error found in a polish walk or reported by a
   user joins a test corpus with the fix a human expected; the suite asserts the offered fix
   matches.

### New rules

| # | Rule | Check |
|---|---|---|
| D15 | More than five errors of one cause are shown as one group with Fix all | test over pasted C++ solutions from the corpus |
| D16 | An internal error names itself as our bug, points at a real span, and offers a report | test over the known internal-error repros |
| D17 | Callers broken by an edited signature group under the edit | API test |
| D18 | A read that fails shows the input line, the expected type and the token found | runtime test over malformed inputs |
| D19 | Every code maps to exactly one concept guide that exists | registry lint |

## Open questions for Ryan

1. **Tone**: "may be None, and print needs a value" (plain, proposed) vs Elm's fuller prose.
2. **Usage logging** for D14 and for the frequency list: yes or no?
3. **Printing an optional**: should `print(?Int)` simply work and print `None`/the value?
   That is a language decision (`decisions.md`); the error design holds either way.

## Gap from today (2026-12-31)

- An optional given where its value is needed (`print(xs.max())`) is said at the argument,
  as "may be None", with `?? -1` (an `Int`) and `!` as fixes. So is an optional where a plain
  value is wanted (a typed `let`, an index, an argument), one side of an ordering, and one in
  a string's hole. Still trait-first: an optional in arithmetic, and the other trait errors. The message does not yet say when this API gives None (the std `empty:` fact), and
  no fix writes the `if let`.
- The editor's diagnostic is a card: the message in prose with code spans, notes, each fix a
  row (the edit, then when to pick it, where its title is `write \`edit\`: when`), and the
  code's page. Fixes whose titles are not in that form show as one line.
- Fix coverage is unmeasured; fixes have no "when to pick it"; no preview; no "fix all".
- Diagnostics and hover are separate popups; no problems strip; Run prints text.
- Traps show a line number, not values or a likely cause.
- No habits corpus; error pages are thin; `E9999` at line 1 exists (`@memo(array)` over a
  run-time range).

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
