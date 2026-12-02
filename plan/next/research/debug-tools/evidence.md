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
| E1 | `cargo build -p cpl-next` left `target/debug/cpl-next` (package `cpl-cases-bin`) stale; a checker fix "did nothing" | A stale artifact | binary mtime, after ~10 probes | 15 min | binary refuses when stale (landed 1d1ff7029) |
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
