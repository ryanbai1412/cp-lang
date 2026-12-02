# Debugging tools: evidence

Step 1 of the debugging-tools design (Ryan, 2026-12-01: "invest heavily into debugging tools ...
start out with the different classes of bugs and requirements"). Sources: this week's fix
commits on the new pipeline (76 matching fix/revert/wrong/false, of which 22 `check(next)`,
16 `check`, 13 `stdlib`, 3 reverts), the p1.7 session transcripts, agent memory notes, and
`tests/status.tsv`. Times are from the transcripts, rounded.

**This is a living log.** Every bug fixed appends a row to the episodes table: what happened,
failed signal property and class, how it was found, cost, and what would have prevented it (see `design.md` §0).

## Where the suite stands

`next` config: 4737 pass, 479 wrong-reject, 450 unbuilt, 114 wrong-error, 19 bad-header,
12 timeout, 12 wrong-output, 7 wrong-accept, 4 error-typed. The interpreter: 13 wrong-output,
9 wrong-trap. Every non-pass row is a debugging job; the wrong accepts are the ones with no
symptom.

## Episodes

| # | Episode | Class | How it was found | Cost | What would have cut it |
|---|---|---|---|---|---|
| E1 | `cargo build -p cpl-dev` left `target/debug/cpl-dev` (package `cpl-cases-bin`) stale; a checker fix "did nothing" | A stale artifact | binary mtime, after ~10 probes | 15 min | binary refuses when stale (landed 1d1ff7029) |
| E2 | the case runner's oracle binary was stale; "11 better, 0 worse" was really 177 worse | A | rebuilt both, reran 2963 cases | ~25% of 1.5 h, plus wrong reports to Ryan | build identity checked by the runner (7ed2b1727) |
| E3 | rebuilds silently left a stale binary (earlier day) | A | timestamps | unknown | same as E1 |
| E4 | shared `CARGO_TARGET_DIR`: binary and std from another worktree | A | `strings` on the binary | unknown | identity names its checkout |
| E5 | `compare.py` judged a stale binary; a refusal broke main | A | CI | main red | identity in every report |
| E6 | union merge duplicated `passing.txt` lines; tests panicked | A generated file | test panic | small | generated files carry and check their inputs |
| E7 | own check skipped `Arg::View` args, so a view stored into an owning param was silently accepted | C wrong accept | reading code after `dump-ir` showed `view s` | 20 min | per-argument mode trace; lint against `let .. else { continue }` over IR variants |
| E8 | generator region target missing from live uses; write after `windows(xs, 2)` accepted | C | IR dump read by hand | 30 min | live-lend trace per statement |
| E9 | three closure-B holes (callback pushes while callee iterates, one closure deeper, held closure while capture lent `mut`) | C | adversarial thinking | hours | dynamic aliasing oracle + generated programs |
| E10 | first liveness attempt: 985 wrong rejects | B wrong reject | broad run, then hand triage | ~2 h | regressions clustered by rule and site; trace |
| E11 | loop-local optional read held as a lend across the turn | B | minimised by hand | 30 min | trace; reducer |
| E12 | `m != Own` mode change rejected swap-like generics | B | focused run | 20 min, reverted | fast focused run with diff by cause |
| E13 | passing a generic value to a fn value counted as a move (lowering's temporaries) | B | IR dump | 30 min | which checker rule emitted it (track diagnostics); temp origins in dumps |
| E14 | yielding a local twice was E0608 | B | case failure | 15 min | track diagnostics |
| E15 | `Mat<Mod7>.rref()` lent its receiver because `Mat<T>` mentions `T` | B (design gap) | case groups | 30 min | clustering |
| E16 | std's read index returned owned `T`: every heap element read was a silent deep copy (`r.len` printed a stale 2) | D silent wrong output | probing a closure case | hours, latent for weeks | copy accounting (`// copies:`), dynamic oracle |
| E17 | 6 crashes on nested-fn closures | E crash | case run | open | reducer; panic with IR context |
| E18 | lowering left a domain `ord` call inside `Add` | E IR invariant | IR verifier (152149266) | caught at once | (works: keep extending the verifier) |
| E19 | `CPL_OWN_DUMP` deleted because stages may not read env (80f9fd582) | tooling gap | ratchet | the only own dump went | events emitted by stages, read by the driver |
| E20 | `split` rows under load that pass alone | G nondeterminism | rerun alone | ~1 h of false regressions | rerun-alone triage built into the runner |
| E21 | std rewrite: 93, then ~350 own diagnostics across std modules | F std at scale | `--std-modules` counts | days | clustering; per-site explanation; std checked whole (in progress) |

## Classes

- **A. Stale or mismatched artifacts** (E1–E6). The most expensive class by wall time, and the
  worst: it makes every other result wrong, including what Ryan is told. Twelve ways it can
  happen are listed in the design.
- **B. Wrong verdict with a symptom** (wrong reject, wrong error; E10–E15). The question is
  always "which rule fired, on what state?". Today answered by `eprintln!`, rebuild, remove.
- **C. Wrong accept / unsoundness** (E7–E9). No symptom: found only by reading code or by
  adversarial thought. Needs an independent oracle and generated programs, not better logs.
- **D. Silent wrong output** (E16). The program runs and is wrong. Needs copy accounting and
  dynamic checks the reference interpreter can make.
- **E. Crashes and IR invariant breaks** (E17, E18). The verifier works where it exists; crashes
  need a reducer and panics that print the IR around them.
- **F. Std at scale** (E21). Hundreds of diagnostics of a few kinds; needs grouping and
  per-site explanation more than depth.
- **G. Nondeterminism under load** (E20).
- **H. Compile-time performance** (not in this week's evidence; `loopbench` and `xtask work`
  cover it today).

## Commit history (scripted, 2026-12-01)

Since the new pipeline began (2026-11-22): 2867 commits touch `crates/cpl-driver*`,
`crates/cpl-cases*`, `xtask`, `std`, `spec/core`; 202 have fix-like subjects; 74 of those touch
compiler or tooling code (`core-fixes.tsv`). Over the whole repo,
1269 of 15570 commits are fix-like (`fixes.tsv`, keyword-classified; 769 unclassified, so
keyword classes are only a rough guide). Read by hand, the 74 core fixes fall into:

| Pattern | Count | Examples | Failed property | Level that would stop it |
|---|---|---|---|---|
| Ledger churn: syncing `std-unchecked.tsv`, wrong-verdict lists, passing lists after a fix | ~14 | 0a5b18160, 90ec98021, 7274d6ea9, cc947141f, 987a57d96, d337f7b43, 2774e08d0, f73721026, 1185cea1b | Fast, True | prevent: derive lists from runs, never hand-sync |
| Stringly state: behaviour from names or debug text | 5 | 312f121df (`$` temporaries), c47252cba, 9a83a058a, 7f8ac4252 (lambda sets from debug text), fc695a9a1 (`std.` prefix) | True | prevent: typed flags; arch `no-name-gates` (exists) |
| Fixpoint and cycle bugs | 4 | 70fd9586e (round cap), bcfa68f0f, 1b5ba3b8c, bb4c7da81 | Complete | detect: verifier + generated recursive programs |
| Std bodies wrong under new rules | 7 | ec4d7da38, 5c834edc3, c4816e7b0, 53e0fb602, 7d370af76, e0cdc7ba5, 7653eccd6 | Pinpointed | explain: grouped diagnostics with origins |
| Reverts of designs or changes | 6 | e44810d77, 431714b64, 8ef491996, a4e2d3b7c | Fast | detect earlier: focused run before landing |
| Tooling drift: unstable `--fix`, stale CI filters, hung case, duplicated lines | 6 | 953fd12ab, 064f3f650, fa6f4dd11, 21e631312, a4e2d3b7c, 3df2d30d5 | True | prevent: idempotent generators with tests |
| Panics as errors, debug knob removed | 2 | d64082571, 80f9fd582 | Pinpointed | explain: events and origins |
| Checker rule fixes (verdicts) | ~25 | 1df7326d3, 2d6c11a94, 303ab074b, 9657bff0e, 727e3684d | Pinpointed | explain: `--log`, origins, facts |
| Broke something else, fixed after | 1 | 64eda7c14 | Fast | detect: focused run covers dependants |

## Classes by failed signal property (design.md §0)

| Property | Classes |
|---|---|
| True | A (stale artifacts), G (nondeterminism) |
| Complete | C (wrong accepts), D (silent wrong output) |
| Fast | all, via 4–5 min focused runs and commit-time arch errors |
| Pinpointed | B (wrong verdicts), E (crashes), F (std at scale) |

## What the evidence says

1. Class A cost the most time and trust; it needs a structural rule, not care.
2. Classes B and E share one missing capability: seeing a stage's internal decisions for one
   program, without editing the compiler. The purity rule removed the only one (E19).
3. Class C is not a logging problem. Only an independent oracle finds bugs that show nothing.
4. Most cost after the root cause is found is triage at scale (E10, E21): many rows, few
   causes.
