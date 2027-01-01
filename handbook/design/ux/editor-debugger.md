# Playground debugger — inspect one execution

**Playground implementation and longer-term interaction design**

The [single-run walkthrough](../../../web/content/docs/guides/testing.mdx#inspect-a-single-run)
covers the available controls. Debug records the selected case or a Stress
input. It indexes calls, returns, global writes and local bindings by
source line and invocation. It retains one recording across edits and
failed builds. The remaining design below includes statement stepping,
scope lifetimes, output ranges and collection deltas.

I have my submission and an input. Something about the output surprises me.
I want to see what my program did while I still remember what I meant.
The debugger takes just the source, input and run settings. A successful exit,
an empty output and a trap are all ordinary entry points.

## Start from a question

Pick **Debug** next to Run on the current [case](editor-run.md). With multiple
cases, the button names the selected one. From an existing result, **Inspect
run** uses its frozen source, settings and stdin. If the editor has changed,
offer **Record current code** on those same bytes beside **View recorded source**.
An ordinary Run saves no timeline. When recording requires another execution,
label the action **Record again** and show that execution's own output.

After recording, the editor shows the exact source that ran. The right pane
has three starting points. A trap selects its source and last committed state.
Otherwise the pane keeps the output in view alongside the final bindings.

- **What did this line do?** Choose an executable line. Show its visits with
  loop indices, enclosing call and the change on each visit. Jump to the last
  visit, then move back through just those visits. An unvisited line says
  “Never reached” only after a complete recording.
- **When did this value change?** Select a binding in the source or state pane.
  See its writes in this call, including writes that left the value unchanged.
  “Changes only” filters by a recorded value change. Selecting a row moves
  the source, stack and state together.
- **Where did this output come from?** Select a span of output to visit its
  print. For output assembled by several writes, show the contributing sites.
  Inspect the arguments recorded there. Offer history for a selected binding.
  A matching printed number alone establishes no causal link.

## Walkthrough — why is the total growing?

Paste this program, enter `2` as input and press **Debug**. Leave Expected
output blank. This example uses the [driver's trace fixture](../../../crates/cpl-driver/src/trace/tests.rs).

```cp
var total = 0
fn add(x: Int) -> Int = x + 1
fn bump(k: Int):
    total = total + add(k)
let n: Int = read()
for i in 0..n:
    bump(i)
print(total)
```

The output is `3`. Select `total`. The debugger can answer a specific
question immediately — which call added two?

```text
Case 1   Input 2   Output 3                      Back to code
──────────────────────────────────────────────────────────────
  3  fn bump(k: Int):                  total     Writes   3/3
▶ 4      total = total + add(k)        line 1    initial    0
  5  let n: Int = read()               bump(0)   0 → 1
  6  for i in 0..n:                  ▶ bump(1)   1 → 3
  7      bump(i)
                                       Inside bump · call 2
                                       k = 1     add(1) → 2
                                       Before   [After]
  Previous write     Next write        Step back    Step over
```

Select **Before**. The right-hand side has finished and `total` is still 1.
Step back to the return from `add(1)`, then visit its entry and inspect
`x`. **Back** returns to the second write with the same history filter.
**Previous write** goes to the first call of `bump`. These are different
actions. Back undoes navigation, while stepping moves through execution.

The current recorder provides the three writes, calls and shown results.
The screen above is a proposed presentation. It needs an explicit distinction
between a write and a source statement that may contain several calls.

## Try it on a contest problem

For a subset DP, choose the line updating `cans` inside the innermost loop.
Narrow to one permutation and mask within the current call. Keep `i`, `cv`
and `cans` pinned as you move to the next visit. If a local `k` shadows an
outer one, each links to its declaration. Moving outside its lifetime shows
“Out of scope”. No watch evaluates code or repeats a side effect.

For a table, select `dp[mask]` at one visit. Freeze the actual key by default,
show it in the watch label and follow the cell back through updates. Offer
**Follow mask** as a separate moving watch. A resize, new allocation or
different domain ends the original cell's history. An assignment of the same
value appears under Writes. Never infer these events by parsing a formatted
array or comparing abbreviated previews.

## What moving through time means

The cursor is a boundary in one immutable recording. Step into enters a call.
Step over advances to the next user statement in the same frame or its caller.
Step out selects the return. Reverse actions use those same boundaries.
Collapse library internals initially. Keep each iteration distinct, even for
a one-line loop. Display the selected frame, line visit and whether state is
before or after the selected operation. A trap commits no pending write.

Show the selected value and what changed nearby first. Expand a collection
around its selected key, with the domain and omitted ranges visible. Page
through large histories and virtualize large tables. A timeline is a secondary
way to move. Every action has a labeled keyboard-reachable control. In the
history list use Up/Down for visits, Enter to inspect and Escape to return to
the originating line. At phone width switch between source and state while
retaining the same visit and pinned values. Announce the new frame and change
once. Keep focus on the action that moved time.

## Edit, stop and recover

**Edit here** returns to the working file at the selected location if it still
matches the recording. Preserve the input, active case, caller's selection
and undo history. Keep the old recording explicitly labeled **Earlier code**
and its locations attached to the captured source. **Debug again** records
the current text on the frozen input. Restore a watch only if its binding
can be identified unambiguously. Otherwise ask for a new selection. A failed
build leaves the previous recording available.

Record in a cancellable worker only on request. Capture the build ID, source,
stdin and settings locally. Stop cancels building or recording. A hard worker
termination may leave no usable events. Keep the last complete recording.
A recorder that reaches its byte or event budget seals the available prefix
and reports **Recorded through line …**. Label missing state and skipped
history explicitly. Distinguish that cap from a program step limit or trap.
Offer editing the input and recording again. A build mismatch allows reading
a saved capture with its original text, with the current version identified
before a rerun. Sharing code excludes recordings by default.

## Build order and checks

1. Expose a bounded [recording](../../../crates/cpl-driver/src/trace.rs) for
   one selected case through the API and worker. Index source sites, call
   instances and binding IDs. Start with call navigation and recorded writes.
   Check the fixture above in both directions, including the two calls at
   the same line, parameters, returned values, and history after an edit.
2. Add statement boundaries, scope lifetimes and output byte ranges. Check
   repeated prints of identical text, a nested call on one line, recursion,
   shadowing, a trap before a write, no output, cancellation and truncation.
3. Add structured collection deltas and checkpoints under a measured memory
   budget. Compare reconstructed states at arbitrary visits with forward
   execution, including same-value writes, aliases, whole-row replacements,
   fresh domains and key changes. Exercise keyboard-only use, both themes,
   narrow layouts and a long run. Keep the ordinary Run path free of the
   recording cost.

The [run API](../../../crates/cpl-api/src/run.rs) and Playground implement
the first step. The [standalone viewer](../../../tools/trace/README.md)
demonstrates navigation on saved data.
