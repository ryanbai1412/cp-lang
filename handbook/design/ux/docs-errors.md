# Error pages: one page per error code

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R1 (programs checked), R5 (links), errors checklist |

The editor's error card (`editor-diagnostics.md`) has room for one situation and one fix. Its
"Learn more" link opens the page for that code. The page is where the rule is taught: why the
language says no, every common way to hit it, and every way out.

## What good looks like

A contestant prints an optional and gets an error. The card offers `?? -1`; they want to know
why. One click opens the error's page in the side panel, beside their code. The first screen
shows their situation in one sentence, a ten-line program that reports the same error with the
same squiggle, and the fixed program next to it. They run both there. Two minutes later they
understand optionals well enough not to hit it again.

## Who arrives, and with what question

| Arriving from | Question | The page's answer |
|---|---|---|
| The editor card's "Learn more" | "why is this an error at all?" | the rule in three sentences, then the fixes |
| A search engine with the message pasted | "what does this mean?" | the message is on the page verbatim, with its code |
| The CLI (`cpl explain E0412`) | the same content in the terminal | one source for both |
| A runtime trap in Run output | "what failed, and on which input?" | trap pages: what was checked, how to find the input |
| Someone from C++, Java or Python | "but this works in my language" | "Coming from" notes on the page |
| Browsing `/errors` | "what can go wrong with indices?" | the index, grouped by topic, searchable |

## Anatomy of a page

```
E0412  An optional is used where its value is needed                [type error]
────────────────────────────────────────────────────────────────────────────────
What happened      You have a `?Int`: an Int that may be missing. `print`, `+` and
                   indexing need the Int itself.
Reports it  [▶ Run]            │ Fixed  [▶ Run]            (tabs: ?? · ! · if let · match)
  let i = xs.find(7)           │   let i = xs.find(7)
  print(i)                     │   print(i ?? -1)
        ^ `?Int` has no …      │
Ways out           ?? default    when a missing value has a natural answer    O(1)
                   !             when it cannot be missing; traps if it is
                   if let / match   when the two cases do different work
Why the rule       three sentences: what bug class this removes
Other ways to hit it   four short programs, each with its message and fix
Coming from        C++: `-1` / `end()` sentinels · Java: `null`, `Optional` · Python: `None`
Related            E0413, E0277 · guide: Optionals · std: `find`, `first_ge`
```

- The message shown is the compiler's own text, produced at build time from the program on the
  page, so the page can never drift from the compiler.
- Every program runs in place and opens in the playground.
- Fix tabs match the quick fixes the editor offers, in the same order, with the same "when to
  use it" line.
- Runtime traps get the same page shape, with "how to find the failing input" (stress, the
  print lens) in place of "Fixed".

## The index (`/errors`)

Grouped by what the user was doing (reading input, indexing, optionals, borrowing, numbers and
overflow, traits, modules), not by number. A filter box matches code, message words and foreign
terms ("null pointer", "index out of range", "ConcurrentModification"). Each row: code, one-line
situation, kind (error, warning, lint, trap).

## Worked examples

1. **Type error with several fixes:** the optional page above.
2. **Habit:** `a.size()` → page says "CP Lang writes `a.len`", lists the whole family (`push_back`,
   `length`, `append`), links the idiom table.
3. **Runtime trap:** index out of range: what was checked, the value and the bound in the
   message, how debug and release differ, how to reproduce.
4. **Borrow error:** two-program diagram of who holds what, with the lines highlighted.
5. **Lint:** why it is only a warning, how to silence it, when silencing is right.
6. **Input error:** "expected an Int in 1..=n, read 0 at line 3 of the input".
7. **Internal error:** says it is our bug, how to report it, the usual workaround.

## States

Unknown code: nearest codes and the search box. A retired code: what replaced it. No
JavaScript: programs and messages are static text and still readable.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| E1 | Every code the compiler can report has a page; every page's code exists. | generator test against the registry |
| E2 | The message on a page is what the compiler prints for the page's program. | built from the compiler at build time |
| E3 | Every page has a failing program and at least one fixed program, and the fixed one compiles and runs. | build runs both |
| E4 | The page's fixes are the editor's quick fixes, same order and wording. | shared source, golden test |
| E5 | Pasting any message into search finds its page first. | search benchmark category "error text" |
| E6 | Every page names the situation in plain words before any trait or type-system term. | lint: first sentence has no trait name |
| E7 | `cpl explain` prints the same content. | CLI golden test |

## Prior art

Rust's error index and `rustc --explain`; Elm's error messages and guide links; TypeScript's
error pages (typescript.tv); Clippy's lint list (searchable, grouped, with "why is this bad");
ESLint's rule pages (incorrect and correct code side by side).

## Open questions for Ryan

1. Group the index by task (my pick) or by code number?

## Gap from today (2026-12-31)

Have: `/errors` and a page per code with a reporting program and "The fix". Missing: several
fixes with "when to use", "why the rule", other ways to hit it, "Coming from" notes, runnable
programs side by side, the filter box and task grouping, trap and input-error pages in this
shape, checks E4 to E7.

## Changes

- 2026-12-31: first written.
