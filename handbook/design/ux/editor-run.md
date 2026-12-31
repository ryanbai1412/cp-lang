# Run, input, output, C++ and Share

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Draft for Ryan's review |

The playground answers "does my program work on this input, and what will the judge get?"

## What good looks like

Ctrl+Enter runs. The first run shows a skeleton ("loading the compiler, 1.3 MB") then output in
well under a second after load. Output sits beside the code at ≥1280 px, below on a phone, and
is never below the fold on a laptop. A trap shows the line, the values that broke it, and a link
to the line. Several test cases run at once, each with expected output and a pass/fail mark.
"Copy C++" copies the judge-ready file; Share makes a link that never changes (site/R10).

## Worked examples

1. **Wrong answer on sample 2**: cases run on Ctrl+Enter; case 2 shows red with expected
   `3` vs got `4`, a diff, and its stdin; the other cases stay green.
2. **A trap**: "index 5 out of range 0..5 at line 12" with line 12 a link, and the values of
   the line's locals at that moment.
3. **First visit**: the Run button reads "Loading compiler (1.3 MB)…" with progress, then
   runs the program the reader already pressed Run on.

**Is three enough?** Also: TLE (time shown, a hint to check complexity), paste a whole
Codeforces sample block, and "Copy C++" with the judge's flags.

## Rules

1. **Instant feedback**: compile errors as you type; Run latency budget in CI.
2. **Output always visible** without scrolling at 1280×800.
3. **Test cases, not one input box**: add a case, give expected output, see pass/fail and a diff.
4. **Errors at run time link to code**: a trap message's line number is a link.
5. **Loading states** for every wait (compiler download, compile, run), never a frozen button.
6. **The C++ is the judge's**: same as `cpl build`; copied, not shown by default.

## Prior art

- Codeforces/AtCoder custom invocation; Competitive Companion test cases; Godbolt (output beside
  source); the Rust playground (share, permalink).

## Gap from today (2026-12-31)

- One input box, no test cases or expected output.
- Output below the editor; at 1280 px it can fall below the fold (pass-2 walk).
- No Run latency budget in CI; no skeleton for the first compiler load.
