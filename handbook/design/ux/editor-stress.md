# Playground stress testing: find a case you can solve by hand

**Playground implementation and longer-term design.** Part of [Run and cases](editor-run.md)
and [journey J7](../../product/journeys.md). The [first milestone](../../product/milestones.md)
needs a useful brute-force loop, not a general debugger.

## Available in Playground

The [stress guide](../../../web/content/docs/guides/stress.mdx) covers the current
workflow. Brute and Generator are local CP Lang drafts. Copy selection reuses
the reads the author chooses. Each seed runs the generator once and sends
identical input to two isolated programs. A mismatch or trap starts bounded
shrinking of integer draws. Replay and Add as test use the selected input
verbatim. The worker holds one document per role to reuse builds.

## Longer-term design

The following sketches cover the proposed language roles, shared source
and automatic generator inference.

The samples pass. The judge says wrong answer. Open **Stress** beside **Tests**,
write the slow version and press **Start stress**. The result should be a tiny
ordinary input you can reason about, not a seed you have to turn into a program.
Fix the solution in place. **Check fix & continue** tries that input first.

## The first minute

```text
solution.cp                         Run tests      Copy C++      Share
───────────────────────────────────────┬─────────────────────────────────
 1  let n: 1..=8 = read()              │ Tests   Stress
 2  let a: [n]1..=9 = read()           │
 3  var best = 0                       │ Compare with a brute
 4  for i in 1..n:                     │ Write the slow, simple version.
 5      best max= a[i] - a[i - 1]      │ [Add brute]   Use existing…
 6  print(best)                        │
                                       │ Inputs from lines 1–2
                                       │ n: 1…8 · a: n values in 1…9
                                       │ Preview inputs    Customize
                                       │
                                       │ No brute?  Check for crashes
                                       │ Try a broken example
```

**Opening Stress changes nothing.** Keep the solution, caret, samples and
their verdicts. Show the next missing step, not four empty editor panes or a
disabled Start with no explanation. The example opens a separate draft.

**Add brute** previews an ordinary `@alt(program)` declaration with the same
reads and an empty algorithm body. Insert it in one undoable edit, focus the
body and select the placeholder. Never duplicate the suspect algorithm. Only
copy reads whose dependencies the compiler can preserve; otherwise open a
plain stub with the expected input beside it. Never run a placeholder.

**Use existing** lists compatible declarations with signatures. Show exactly
what will be annotated; never infer a role from a name like `slow`. If the file
already declares the roles, skip setup. Selecting a role jumps to its definition;
Back restores the previous selection and scroll position.

**One file, one undo history.** Solution, Brute, Generator and Checker are
navigation targets in the same editor. The side panel shows settings, input and
results. This keeps helpers, imports, diagnostics and sharing coherent. Don't
create a hidden concatenated program, a parallel project format or a popover
over the code. Copy C++ continues to build only the submission.

**Already have `fast` and `brute`?** In the full design, choose **Compare a
function**, pick `fast` and its matching `brute`, then confirm `@alt(fast)`.
The normal driver still reads and calls `fast`. If it never calls that
function, report **No calls compared** and link to the driver. Don't claim
the answer was checked. Use whole-program mode to test the driver itself.

## What the first failure looks like

Find the largest increase between an earlier and a later price, or zero.
The solution above only compares neighbors. The brute tries every pair:

```text
@alt(program)
fn brute():
    let n: 1..=8 = read()
    let a: [n]1..=9 = read()
    var best = 0
    for i in 0..n:
        for j in i + 1..n:
            best max= a[j] - a[i]
    print(best)
```

This is target syntax. With today's WASM running the bodies separately, a
manual `Rng(2)` generator drawing `n` then the prices gave `7 / 6 1 4 8 7 9 3`.
The largest adjacent rise is 4, but buying at 1 and selling at 9 earns 8.
The smaller example below was checked by hand and run separately; it is a
design fixture, not the output of a working shrinker or a promise about auto seeds.

```text
solution.cp                             Tests   Stress
───────────────────────────────────────┬─────────────────────────────────
 1  let n: 1..=8 = read()              │ Outputs differ · seed 2
 2  let a: [n]1..=9 = read()           │ Saved on this device
 3  var best = 0                       │
 4  for i in 1..n:                     │ Smaller (3)   Original (7)
 5      best max= a[i] - a[i - 1]      │ Input                       Copy
 6  print(best)                        │ 3
                                       │ 1 2 3
 8  @alt(program)                      │
 9  fn brute(): …                      │ Solution       Brute
                                       │ 1              2
                                       │ Line 1, token 1: 1 vs 2
                                       │
                                       │ [Replay input]  Add as test
                                       │ Edit brute      Share failure
```

**Why three prices?** With two, every possible trade is adjacent. With
`1 2 3`, each step earns 1 but the endpoints earn 2. You can now see the
missing comparison without a trace, a highlight guessing the guilty line or
a wall of passing outputs.

Replace the neighbor loop with a running minimum:

```text
var low = a[0]
for x in a:
    best max= x - low
    low min= x
```

On edit, label the result **Previous code** and promote **Check fix & continue**.
It should say **Saved case now agrees: 2. Testing new inputs…** before the
first new result. If it still differs, show both fresh outputs on the same
input. No second copy, second shrink or trip back to setup.

## How inputs and answers work

| Question | Default | If that's not enough |
|---|---|---|
| What runs? | The current solution against `@alt(program)` on identical stdin with fresh state. | `@alt(f)` compares a part at actual call sites. Report the first differing call, arguments, returns and source link. No arbitrary calls bypassing preconditions. |
| What inputs? | Use the compiler's typed reads. Show bounds, dependent lengths, index base and three copyable examples from the upcoming stream. Preview consumes no rounds. | **Customize** offers size limits or **Add generator**. A file's `@gen` replaces automatic draws and prints judge input. Validate against the reads. |
| What if bounds are missing? | Point at the exact read: “How large can n be? It sets the length of a.” | Offer a stress-only cap where supported, or scaffold `@gen`. Never silently edit the solution or assume a permutation, connected graph or distinct values. |
| What counts as equal? | For ordinary stdout, propose the same decimal-token comparison as Playground Tests. Ignore debug output. Highlight the first differing token, its line, missing or extra tokens, and allow raw view. | The shared engine owns the relation. Show its name. Explicit relations, tolerances and checker verdicts outrank default equality. Never add a second comparator in React. |
| Many correct outputs? | **Use checker** runs `@check` against input and each output, not the solution's internal state. Don't flag two valid constructions for differing text. | A brute can still check feasibility where a checker can't disprove “impossible”. A checker crash is not a rejection. |
| No brute? | Offer explicit **Check for crashes** when supported. The summary reads “No crashes. Answers not checked.” | Never silently downgrade comparison when a brute is broken or absent. |

**For a subset DP.** Start with whole-program comparison so even a wrong
`zip` or preprocessing step is tested. For `@!multitest`, show the real leading
test count and both rows of `n` masks. Start with one test, limit `k` to 5
for the brute, and draw masks from the resulting domain. If `k` shrinks, the
masks must still fit. Keep the contest bound of 20 in the solution. Offer
multi-test batches to catch leaked state; retain all necessary preceding tests.
Until this shape is supported, name the unsupported read and offer the
generator path, not a stream of invalid integers.

```text
Inputs from reads                 Preview · one test
n: 1…6     k: 1…5                  1
Two arrays of n masks             2 3
Each mask: 0…(2^k − 1)            5 0
                                  6 7
```

Here `n` was an unbounded `Int`; the contestant supplied 1…6 for the
generator. These are example settings, not inferred problem constraints.

## Running without losing work

| State | What the contestant sees and can do |
|---|---|
| Ready | **Start stress** · 100 new comparisons or 5 s, whichever comes first. **Options** exposes count, time, size and seed. Start small: cap size at 8 for the quick preset, intersect with declared and brute bounds, show actual ranges. A size cap is not a cap on every numeric value. |
| Preparing | **Loading compiler**, then **Building solution and brute**. Start acknowledges immediately. No fake percentage. Stop is available even before case one. |
| Replaying | **Checking saved inputs 1 of 2**. Run them in stable seed order using current code and roles, before starting the fresh budget. Stop at the first failure. An incompatible input stays visible with its reason and a choice to edit or archive. |
| Searching | **37 of 100 agree · 1.2 s · seed 41 · Stop**. Count valid completed comparisons only. Update at most ten times per second. Show rejected draws and observed size range separately. No per-pass log. |
| Shrinking | **Outputs differ · 7 → 3 values · Stop shrinking**. Show and save the original immediately. Keep the visible selection stable while searching; offer the latest verified smaller case. Stop keeps the best so far. |
| Finished | **1 saved case passed · 100 new cases agree · n reached 1…8**. Say when time, not count, ended the search. **Run more** continues the stream. Never say “Correct” or report zero comparisons as success. |
| Interrupted | **Stopped after 37 comparisons** with the last completed round and **Resume**. Changing code, roles or options invalidates continuation; retain the last result as previous and offer a fresh run. |

**Protect focus.** Switching to Tests doesn't cancel a run. Keep Stop and a
quiet status visible. Never switch tabs or scroll the editor on completion.
Editing cancels the old job; ignore late messages by job and source revision.
Only one execution job at once. Offer Stop before another Run or build; never
cancel it implicitly just because a shortcut was pressed.

**Shrink valid choices, not input text.** Regenerate from a smaller recorded
draw sequence. Recheck lengths, caps and constraints. Keep only a strictly
smaller input with the same failing role, part and kind, including trap code.
Don't replace a disagreement with a crash. Stop after a full sweep without
improvement, 1,000 candidates or 2 s. Say **Smallest found**, not “minimum”.
If generation can't be replayed, retain the original and explain why.

## Replay is not randomness

**Replay input** runs the selected bytes against the current implementations,
without generation or shrinking. **Repeat run** restores options and the
starting seed. Record the compiler and generator versions, original source
revision, base seed, zero-based round, size and failing seed. Keep unsigned
64-bit seeds as decimal text in the browser. A new run chooses a visible seed;
a pinned seed stays fixed. Round r uses base + r modulo 2⁶⁴, including rejected
attempts. Preserve r when resuming so the size schedule doesn't restart.

The same inputs and versions reproduce the same ordered rounds, not a
machine-independent number of rounds per second. Use the earliest failing
round even if workers finish out of order. A time-limited shrink can stop at
different points. On version drift, warn and prefer exact saved input over
regenerating. If replay disagrees with the recorded result, show both and
mark **Not reproduced**; don't overwrite the evidence.

**Saved by Stress** belongs to this draft, separate from hand-written samples.
Persist the original and best verified input together with outcomes and replay
metadata. Deduplicate identical inputs, keep passing regressions until removed,
and allow archive with Undo. If storage is full or unavailable, say **Only in
this tab** and offer Copy or Download. Never claim a save before it succeeds.

**Add as test** appends the selected input and complete brute output as an
editable expectation, selects it in Tests and offers Undo. Do not overwrite
user cases, duplicate an identical case or silently replace a conflicting
expectation. Use input only when there is no trusted unique answer. If Tests
can't express the check, label it **Input only** and retain the Stress replay.
At the 64-case limit offer copy or removal, never eviction. A later brute edit
cannot silently update the expected output of a promoted test.

## When something goes wrong

| Situation | Response |
|---|---|
| Build failure | Name the role, show the ordinary diagnostic and **Go to line**. Run zero rounds. Preserve the last failure. |
| Invalid generator output | Show the actual input, seed and violated read. A malformed custom generator stops. For rejected automatic draws count retries separately; after a bounded sample with over half rejected, show the constraint and offer `@gen`. |
| Solution traps or hits a deterministic limit | Show input, location, error and available brute output. Shrink for that same failure. Distinguish interpreter steps from judge time. |
| Brute crashes or times out | **Brute failed** with its line or limit. Offer **Edit brute** or **Reduce size**. Do not blame the solution or use a partial answer. If both trap, show both, not an agreement. |
| Checker rejects | Show which output it rejected and its reason. A failing checker implementation, truncated output or invalid text is inconclusive, never a pass. |
| Worker dies, stalls or cannot load | Preserve acknowledged results. Offer **Retry** and the last input if available. A browser watchdog is not a judge verdict. |

## Keyboard, small screens and privacy

At desktop width use the existing resizable Tests column. Below 1024 px use
the same bottom sheet as Run: sticky status and Stop, input above stacked
outputs, **Back to code** restores the caret. Keep wide output scrollable
inside its pane. Never require hovering to copy, replay or see the difference.

Keep Ctrl/Cmd+Enter for ordinary Run and Shift+Ctrl/Cmd+Enter for the selected
case. Arrow keys switch focused tabs. Tab reaches Start, Stop, Replay and Add
as test; Enter or Space activates. Provide named commands rather than another
global chord. Escape dismisses editor UI first, never discards a result.
Use visible focus, text labels as well as color, and polite announcements for
phase changes and the final diff, not every count. Respect reduced motion.

Run locally in a disposable worker, loaded on demand. No background testing,
execution on opening a link, remote fallback or telemetry containing code,
inputs or outputs. Keep execution step, stack, memory and output limits;
bound generated input, stored history and worker batches too. Use a separate
host watchdog for a stuck worker. Never start a stress worker on page load.

Ordinary Share includes the file, **including any inline brute and generator**,
and normal cases. Say so in the preview. Exclude private failure history and
settings by default. **Share failure** previews the selected input, source,
version, seed and options; outputs are opt-in. Distinguish a full URL from a
short link uploaded to the service. Validate and size-limit both formats,
preserve old links, offer a file for oversized reports and restore shared work
as a separate draft. Don't imply a bare seed captures an edited program.

## What to build first

**Today.** The current [web wrapper](../../../web/lib/cpl.ts) exposes Run and
Build, not Stress. The [WASM shim](../../../crates/cpl-wasm/js/cpl.js) can
execute the three programs separately. A local Node probe with the live WASM
took 9.73 s for 30 warm rounds alternating generator, solution and brute.
That's a warning about this approach, not a browser benchmark. The checked
CLI did not recognize `stress`. Correct misleading guides and provide a
working manual starter until the integrated feature ships.

**First release.** Whole-program brute, bounded integer and dependent-array
reads, preview, Stop, first diff, shrinking, exact replay and Add as test.
Use one compiler-owned stress session with a prepared program per role
([ProgramApi](../../../crates/cpl-api/src/run.rs) already supports repeat runs).
It needs role discovery, a checked input model, deterministic draws, validation,
comparison and shrinking exposed through WASM. Drive short batches in one
worker. Send progress summaries, confirmed failures and terminal events, not
every passing output. The host owns clocks, cancellation and persistence. No
source regexes, hand-built JavaScript generators or separate browser language.

**Make the fallback honest.** If role discovery lands before automatic input
generation, expose **Compare on my tests** for existing inputs. If the engine
can only run programs separately, keep the manual starter. Don't ship a
random button that quietly repeats the same samples or can't be stopped.

**Next.** Prioritize multitest, mask inputs and custom `@gen`, then function
alternatives, checkers and explicit crash-only runs. Share reports once the
format is versioned. Keep unsupported modes out of the UI. Interactive judges,
external executables, parallel search, laws, scale runs and tracing are later.
Expose **Open trace** only when the saved input really opens a trace.

**Decisions before implementation.** The [tool draft](../../../spec/tools/stress.md)
and [role draft](../../../spec/lib/random-stress.md) define the contract to
refine. The [engine sketch](../../../plan/next/design/stress.md) is not a
shipped API. Resolve output equality across Tests and the engine before
promotion; don't silently change precision. The [CLI journey](../../product/cli/stress.md)
allows a run without a brute while the sketch rejects missing roles. Require
a comparison in the first slice and make crash-only a deliberate later mode.

## Release checks

1. Start from a passing sample and add only a brute. Preview and run agree on
   inputs. Inserting and undoing the stub round-trips the original document.
2. Plant the neighbor bug. Verify both outputs, token and line; check that a
   smaller valid witness still fails. Compare engine and WASM on a fixed stream.
3. Stop while loading, comparing and shrinking. Immediately run a sample. No
   stale result changes the new job; stopping a shrink keeps a verified witness.
4. Reload, fix and continue. The saved input runs first, once. A still-broken
   solution stops before any fresh draw. A promoted test survives a brute edit.
5. Exercise unsupported reads, failing brute, limits, storage denial, full
   Tests, changed versions, huge seeds, duplicate cases and invalid links.
   None can report false agreement or silently lose a hand-written case.
6. Repeat keyboard-only, at 360 px and with a screen reader. Check Stop remains
   reachable and the diff is announced once. Keep the existing 2 s diagnostic
   gate. Measure cold start, first comparison, stop latency and warm throughput
   separately; target visible acknowledgement and Stop within 100 ms.

The useful precedent from competitive-programming tools is explicit solution,
brute and generator roles. Borrow replay-first behavior from the Hypothesis
tutorial “Replaying failures”, but make the concrete stdin, rather than an
opaque replay token, the portable result.
