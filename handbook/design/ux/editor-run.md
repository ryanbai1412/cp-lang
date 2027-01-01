# Run, tests, output, C++ and Share

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Semantics | `plan/next/design/editor/features/run.md`, `web.md` |

The playground is where a contestant decides whether CP Lang can replace their setup. Their
setup today is an editor, a terminal, sample files and a script that diffs outputs. The
playground has to be that whole loop in one page: write, run on the samples, see what is
wrong, fix, submit.

## What good looks like

A contestant opens a Codeforces problem and the playground side by side. They paste the two
samples; the page splits them into two test cases with expected output. They write the
solution. Ctrl+Enter: case 1 passes in 3 ms, case 2 fails, and the page shows their output
against the expected one with the differing token highlighted. They fix an off-by-one;
Ctrl+Enter; both green. They press "Copy C++" and paste it into the judge. No file, no
terminal, no script.

## Who runs, and what they are asking

| Moment | The question | What must be true |
|---|---|---|
| First visit | "does this thing work?" | a real program is already there; Run gives output in < 1 s |
| After writing | "is it right on the samples?" | cases with expected output, pass/fail at a glance |
| Wrong answer | "where does my output differ?" | a diff, per case, with the input beside it |
| Crash | "which line, what values?" | the trap card (`editor-diagnostics.md`) |
| Too slow | "is it my algorithm or the tool?" | time per case, measured on the compiled program, and the limit |
| Debugging | "what is this value here?" | `dbg(x)` output separated from stdout, attached to its line |
| Submitting | "what do I paste into the judge?" | one button, the exact file the CLI would produce |
| Sharing / asking for help | "how do I show someone this?" | a permanent link with code *and* cases |
| Coming back | "where was I?" | code and cases restored; a list of recent programs |

## Layout

```text
┌ header ─────────────────────────────────────────────────────────────────────────────┐
│ [▶ Run  Ctrl+⏎]  [Format]  [Copy C++]  [Share]            untitled ▾   ⚙            │
├──────────────────────────────────────────────┬──────────────────────────────────────┤
│                                              │ TESTS            2 of 3 pass  1.2 ms │
│  editor                                      │ ✓ 1   3 ms                           │
│                                              │ ✗ 2   2 ms   ▾                       │
│                                              │   input      expected     got        │
│                                              │   5          3            4          │
│                                              │   1 2 3 4 5               ^          │
│                                              │ ✓ 3   3 ms                           │
│                                              │ [+ case]  [paste samples]            │
├──────────────────────────────────────────────┤ OUTPUT · DEBUG · C++                 │
│ ✗ 1 problem   12:7 r.dist[t] may be None …   │ (stdout of the selected case)        │
└──────────────────────────────────────────────┴──────────────────────────────────────┘
```

- **Side by side** at ≥ 1024 px, the right column 40%, resizable, remembered. Everything
  needed after pressing Run is visible without scrolling at 1280×800.
- **Stacked** below that: editor, then a tab bar (Tests · Output · Problems) that opens as a
  sheet on Run.
- The **tests panel** is the default right-hand view. A case is: input, optional expected
  output, a status, time. A case without expected output just shows its output.
- **Output** tabs: stdout of the selected case; Debug (`dbg` lines, each linking to its source
  line); C++ (read-only, on demand).

## Worked examples

1. **First visit.** A short, real program (read `n` numbers, print the max subarray sum) with
   one case filled in. A single hint, "Ctrl+Enter to run", gone after the first run. While the
   compiler downloads, Run reads "Loading compiler 0.8 / 1.3 MB" with a bar; a press during
   loading is remembered and runs when ready.
2. **Paste samples.** Pasting text copied from a Codeforces/AtCoder statement into "paste
   samples" (or dropping it on the panel) splits "Input / Output" blocks into cases. A
   Competitive Companion listener fills them in directly when the extension is present.
3. **Wrong answer.** As in "What good looks like": the failing case expands itself; the diff is
   token-wise (numbers compared as numbers, trailing whitespace ignored, like a judge's
   checker); long outputs show the first difference with context.
4. **Trap.** The case shows ✗ trap, and the output panel shows the trap card with the line
   link and the values. The editor marks the line.
5. **Time limit.** "✗ 2 — 2.4 s (limit 2 s)". The time is of the compiled program (the same C++
   the judge compiles, run as wasm with the measured slowdown stated), and a note names the
   hottest loop when profiling is on. A run can be stopped (the button becomes Stop).
6. **Multitest input.** One case whose input has `t` tests: the output view aligns each test's
   output with its input lines when the program prints once per test.
7. **Debug output.** `dbg(x, y)` prints `[12] x = 3, y = [1, 2]` to the Debug tab, not stdout,
   so the diff stays clean; it is stripped from "Copy C++".
8. **[Stress test](editor-stress.md).** Compare against a brute in the same file. Generate
   from typed reads or `@gen`, save the failure for replay and offer **Add as test**.
9. **Copy C++.** Copies the single file `cpl build` would emit, with a comment naming the
   compiler version and the judge flags it expects; a toast confirms "copied, 148 lines". The
   C++ tab shows it read-only for the curious.
10. **Share.** One click copies a permanent link (site/R10) holding code, cases and the
    compiler version; opening it shows the same result. "Share with error" includes the
    selected diagnostic, for asking questions.
11. **Interactive problems.** A case can be marked interactive with a judge function; out of
    scope for the first build, noted so the layout leaves room.
12. **Coming back.** The page restores the last program and cases (site/R12); the title menu
    lists recent programs with rename and delete; nothing is ever lost by a reload or a
    navigation to docs.

## Behaviour

| Action | Result |
|---|---|
| Ctrl+Enter | run all cases (Ctrl+Shift+Enter: only the selected case) |
| Type | diagnostics as you type; cases turn grey (stale) until the next run |
| Run with compile errors | no run; the first error card shows in the output panel |
| Click a case | selects it; its stdin/stdout show |
| Edit expected | re-compares without re-running |
| Stop | kills the run, keeps partial output |
| Alt+1…9 | select case n |

Run on every change is a setting (off by default: long-running programs).

## States

| State | What shows |
|---|---|
| Compiler loading | progress on the Run button; the editor is usable; diagnostics appear when ready |
| Compiling | "compiling" for longer than 150 ms only; otherwise straight to results |
| Running | per-case spinner and elapsed time; Stop |
| No cases | a single empty case with a hint to paste samples |
| Output too long | first and last 200 lines, "show all", download |
| Offline | works after first load (the compiler is cached) and says so |
| Service failure (share, save) | the page keeps working; the failed action says why (site/R17) |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| P1 | Results are visible without scrolling at 1280×800 and reachable in one tap at 390 px | browser test |
| P2 | Cases with expected output, pass/fail, token diff | browser test over 5 programs |
| P3 | Pasted Codeforces and AtCoder sample blocks split into cases | unit test over saved statement samples |
| P4 | Run latency after load: p50 < 300 ms for the catalog's programs; first load budgeted | perf test in CI (site/R7) |
| P5 | Every wait has a visible state; a press during loading is honoured | browser test with throttled network |
| P6 | A trap's line is a link and shows values | shared with diagnostics D11 |
| P7 | "Copy C++" equals `cpl build` output byte for byte | test comparing both |
| P8 | A share link reproduces code, cases and result forever | `site.browser` (site/R10 exists for code) |
| P9 | Nothing is lost on reload or navigation | browser test (site/R12) |
| P10 | `dbg` never reaches stdout or the copied C++ | conformance case |
| P11 | Keys: Ctrl+Enter, Ctrl+Shift+Enter, Alt+n, Stop | `editor-parity.mjs` |

## Prior art: what we take, what we leave

- **A contestant's own setup** (samples in files, a diff script): the bar to beat; the reason
  cases are the default view.
- **Competitive Companion + cph (VS Code)**: parse samples from the problem page, run all,
  show pass/fail. Taken whole.
- **Codeforces custom invocation, AtCoder custom test**: one input box. This is today's
  design, and what we move past.
- **Godbolt**: source and output side by side, permanent links carrying everything. Taken.
- **Rust playground / Go playground**: instant share, zero setup. Taken.
- **LeetCode**: cases as tabs with expected/got. Taken; left: hiding the input format.
- **Separate proposals**: the [time-stepping debugger](editor-debugger.md) starts from one case. Multiple files remain out of scope.

## Second pass: journeys we missed, and further improvements

The first pass made Run a sample checker. The second pass follows what happens *after* a
sample fails or the judge says no, which is where contest time actually goes.

### Journeys the first pass missed

| Journey | Who and when | What Run must offer |
|---|---|---|
| **The very first run** | hello world, no input | no test panel in the way: with no cases and no reads, Run just shows output |
| **Multitest problems** | `t` cases in one input | the output is split per inner test where the program's loop allows, so the diff says "test 3 of 5 differs", not "line 3" |
| **Answers that aren't unique** | floats, any valid order, "print any" | per case: a compare mode (exact tokens, float tolerance, any order of lines, or "can't check: any answer"), chosen once per problem |
| **Wrong answer on the judge, samples pass** | the classic | [Stress](editor-stress.md) beside Tests: jump to roles in one file, shrink the first failure and replay it before new inputs |
| **Runtime error** | a trap on case 2 | the editor jumps to the line; the card shows the values; hover shows last values (`editor-hover.md`); the case is pinned first |
| **Too slow** | TLE on the judge | a "scale" run: the same generator at n, 2n, 4n with the measured growth ("≈ n²"), and per-line hot counts; plus an honest note on how browser time relates to judge time |
| **Debugging by print** | the fastest debugger there is | `dbg(x)` output appears beside its line in the editor (a "print lens") for the selected case, and is stripped from the C++ |
| **Big input** | n = 2·10⁵ | upload or generate; the case shows its size, not its text; output is truncated with "show all / download" |
| **Interactive problems** | judge and program talk | say clearly it isn't supported yet in the browser, and offer the local workflow; later, an interactor tab |
| **Submitting** | sample passes | Copy C++ shows the judge-facing facts: C++ standard needed, source size against the judge's limit, and a reminder if `dbg` output remains |
| **After accepted** | done | "Save to my solutions" keeps code and cases under the problem's name; the list is searchable and exportable |
| **Asking why** | stuck | Share includes the failing case and the diff |

### Further improvements

1. **Limits per problem**: time and memory limits (from Competitive Companion or typed) turn
   times into verdicts: a case over the limit is marked, and peak memory is shown.
2. **Run what matters first**: after a failure, the next Run starts with the failing case and
   stops at the first failure by default (a setting).
3. **Watch mode**: optionally re-run the cases a moment after typing stops, when the program
   compiles; results fade while stale.
4. **Check only** (Ctrl+B): compile without running, for the "does it type-check" moment.
5. **A diff worth reading**: aligned by token, first difference scrolled into view,
   whitespace-only differences labelled as such, and a character-level view for strings.
6. **Reading past the input** is explained in input terms: "your program asked for another
   `Int` after the input ended (case 2, after line 4)".
7. **Keyboard**: Ctrl+Enter runs all, Alt+1..9 selects a case, Ctrl+Shift+Enter runs the
   selected case, Alt+N adds a case from the clipboard.

### New rules

| # | Rule | Check |
|---|---|---|
| P12 | A program with no reads and no cases runs without showing the test panel | browser test |
| P13 | Each compare mode judges a fixed set of outputs as expected | unit tests |
| P14 | Stress finds a planted bug and saves a minimal failing case | browser test on a seeded pair |
| P15 | Copy C++ reports source size and warns above the configured judge limit | unit test |
| P16 | Output over 1 MB is truncated without freezing the page | perf test |

## Open questions for Ryan

1. **Cases as the default right-hand panel** instead of one stdin box: yes?
2. **Competitive Companion** integration (needs a small local listener or the extension
   posting to the page): now or later?
3. **Timing**: show wasm time with a stated factor, or run the C++ natively on a server for
   real numbers? The first is free and honest; the second needs infrastructure.

## Gap from today (2026-12-31)

One stdin box and one output area under the editor; output can fall below the fold at 1280
px; no cases, expected output, diff, paste-samples, per-case time, Stop, debug channel, recent
programs or share-with-cases. First compiler load has no progress. Slow Run is in the ledger.

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
