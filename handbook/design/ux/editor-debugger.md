# Playground debugger: step back from a wrong answer

**UX proposal for review · 31 December 2026 · Not shipped**

Part of [debugging journey J7](../../product/journeys.md). Works with [Tests](editor-run.md) on its own and with a [Stress failure](editor-stress.md) when available.

**The first question to answer is “When did this value become wrong?”** A contestant who sees `6` instead of `3` should be able to select the output, find the write that produced it, inspect the previous state, and try a fix without adding prints or losing the failing input.

My recommendation: **record one case on demand and inspect it in the editor**. Start at the symptom, not at line one. Make backward navigation as easy as forward navigation. Don't make the contestant set a breakpoint, configure a launch target or leave their program.

## What exists today

Checked against the compiler and the [live Playground](https://cp-lang.org/play/) on the date above. This section reports what works, not what the older handbook promises.

| Layer | Verified today | Still needed |
|---|---|---|
| Playground and CLI | The browser wrapper exposes Run and Build, not a trace request. `cpl run --trace` rejects the flag. `--steps` is an execution limit. | Record a selected case and navigate its history from the current editor. |
| Compiler | [Recordings](../../../crates/cpl-driver/src/trace.rs) retain events, calls, places, displayed values and outcomes. Three focused driver tests passed. The [run API](../../../crates/cpl-api/src/run.rs) uses events to recover locals for traps. | A bounded user-facing recording API. The [current events](../../../crates/cpl-ir/src/ir.rs) are enter, exit, global write and local binding/write, not a complete source-level timeline. |
| Viewer | The [standalone explorer](../../../tools/trace/README.md) can read saved captures, move through time and display tables. Its 66 Node tests passed. The bundled demos are illustrative captures. | Connect real runs to trustworthy state. A passing viewer test does not show that a user's program can be traced. |

The old pipeline was removed. Treat the [trace specification](../../../spec/tools/trace-debug.md) as a target and the [engine sketch](../../../plan/next/design/trace.md) as unsettled. The sample viewer is useful for testing interaction ideas, not a reason to promise a feature.

## A complete attempt: why did one item count twice?

This is a real 0/1 knapsack program with a deliberately wrong loop direction. The input has one item, weight `2`, value `3`, and a bag of capacity `4`.

```cp
let (n, cap): (1..=100, 1..=1e5) = read()
let items: [0..n](w: 1..=1e5, v: 1..=1e9) = read()
var best: [0..=cap]Int = 0
for it in items:
    for c in it.w..=cap:
        best[c] max= best[c - it.w] + it.v
print(best[cap])
```

```text
1 4
2 3
```

I ran both versions with the current CLI. The code above prints `6`. Reversing the inner loop prints `3`. The screens and step boundaries below are proposed interactions, not screenshots of a working debugger.

### 1. Open from the failing test

```text
Tests    Case 2 · Wrong answer
Expected     3
Actual       6     [Debug this case]
```

**Debug this case** freezes the exact source, input bytes, compiler version and run settings for a new local recording. Keep the original test result. If the source has changed since Run, say **Code changed** and offer **Debug current code on this input**. Don't suggest that a new run explains an old result it hasn't reproduced.

### 2. Land at the print, then follow the value

For a wrong answer, start at the print containing the first differing token **only if** the recording can map that token to its source. Otherwise start at the end with the diff visible. A trap starts at the failing expression with the last valid state.

```text
Case 2 · Solution · Recorded                         [Edit code]
───────────────────────────────────────┬────────────────────────────
 4  for it in items:                   │ Output        6   expected 3
 5      for c in it.w..=cap:           │ Printed here · line 7
 6          best[c] max= ...           │ cap = 4
 7▶ print(best[cap])                   │ best[4] = 6    [Last change]
                                       │
                                       │ index    0  1  2  3  4
                                       │ best     0  0  3  3  6
───────────────────────────────────────┴────────────────────────────
[Back] [Next] [Into] [Out]    ─────────────────────●    End
```

Select `best[4]` in the array or the recorded expression. **Last change** jumps to the most recent change to that cell, not to the last change to any element of `best`. Keep the selected cell pinned. A separate **Return to print** undoes that navigation, not the user's code.

### 3. See what happened on this visit

```text
Case 2 · Item 1 · c = 4                  [Return to print] [Edit code]
───────────────────────────────────────┬──────────────────────────────
 5      for c in it.w..=cap:           │ After line 6 · visit 3 of 3
 6▶         best[c] max=               │ best[4]      0 → 6
                best[c - it.w] + it.v  │ it.w = 2     it.v = 3
                                       │
                                       │ index       0  1  2  3  4
                                       │ Before      0  0  3  3  0
                                       │ After       0  0  3  3  6
                                       │
                                       │ Selected: best[4]    [Pin]
───────────────────────────────────────┴──────────────────────────────
[Back] [Next]    Line 6: [Previous visit] [Next visit]   [Go to…]
```

Before this write, `best[2]` was **already 3**. Select that cell and choose **Last change**. It jumps to `c = 2`, still on item 1. That's the evidence: the transition spent the same item twice. The tool should show these facts, not guess the intended recurrence or label a line “the bug”.

### 4. Fix it without losing the case

**Edit code** restores the live editor at the selected source location. The first edit changes the badge to **Previous code**. Remove live-looking value decorations. Keep the old recording available against its own frozen source, never against shifted lines.

Change line 5 to `for c in (it.w..=cap).rev:`. **Run this case** uses the same input with current code. Show **Case 2 passed · 3** and offer **Debug again** or **Run all tests**. In the new run, `c = 4` happens first, before `best[2]` has changed. A new recording may have a different number of steps; don't jump to a matching step number and imply equivalence.

## What a step means

One cursor owns the highlighted source, active frame, variables, input consumed and output so far. **After line 6** means that execution of the statement has completed. Before the first event say **Before start**. A trap says **Stopped during line 6** and distinguishes completed effects from the failed operation. Never show a future value as current.

| Control | Behaviour |
|---|---|
| **Next / Back** | Move to the next or previous visible source step at the current call level, stepping over nested calls. Crossing a frame boundary shows its caller. Repeated visits to the same line remain distinct. |
| **Into / Out** | Enter the next recorded user call or finish the current frame. Show arguments on entry and the returned value on exit. Imported implementations are collapsed by default. |
| **Previous / Next visit** | Jump between executions of this source statement. Show the visit number, current loop bindings and call context. A line with multiple statements offers a statement choice. |
| **Last change** | Find the most recent transition to the selected value at or before the cursor. From that transition, offer **Earlier change**. Distinguish initial binding, unchanged write, unavailable value and history not captured. |
| **Go to…** | Find a source line, call, output event or test. A location never reached says so only for a complete recording. A line marker is a navigation aid, not a live breakpoint. |
| **Timeline** | Drag to preview a location, release to seek. Keep the previous coherent view until the new state is ready. Name gaps and partial recordings; don't draw an invented total. |

Forward and backward movement inspect a recording. They don't edit values, append output again, consume more input or undo source changes. A true live debugger with conditional breakpoints is a separate decision.

## Use the space for the user's data

- **Start small.** Replace the selected case's result pane with the inspector. Keep the source visible, read-only while inspecting. Preserve scroll, folds, selection, split width, tests and undo history. Close returns to the originating test or Stress result.
- **Show changes first.** A short “Before → After” row leads. Then pinned values, locals in the selected call, and globals. Label shadowed bindings by declaration and frame. A missing value is not `0`, `None` or an empty list.
- **Stay in CP Lang.** Display domain labels, not storage offsets. For `dp[mask]`, let the contestant see the mask and its elements when typed metadata supports it. Make large arrays scroll to the changed index without losing a pinned cell. A grid should keep row and column labels visible. Always offer a plain text value.
- **Explain scope.** Switching stack frames changes which locals are inspected, not time. A recursive `dfs` shows its arguments and call depth. A pin for one invocation cannot silently attach to a different `dfs` or another test's `k`.
- **Don't fake a watch.** Only display captured values. Never call user functions, consume iterators, or parse formatted strings back into arrays. If an expression wasn't recorded, show its available operands instead.

## From Tests, Stress or a crash

| Starting point | Default | Protect against |
|---|---|---|
| Hand-written test | Debug the selected input, even without expected output. | “No expected output” must not become a pass. |
| Runtime trap | Open at the stopped expression with the stack and locals. | Never highlight a nonexistent completed write. |
| Stress mismatch | Debug the selected **Smaller** or **Original** input. Show the role: Solution or Brute. | Preserve both inputs. A seed alone cannot reconstruct edited code. Don't assume the brute is correct. |
| `@!multitest` | Jump to the selected test in the original run. Show its number and input region. | Don't discard preceding tests: they may be the reason a later case fails. **Run in isolation** is a different experiment. |

The Stress and Debug views share a case, not a timeline. If two algorithms agree on input but traverse it differently, step them independently. Only align on a real shared checkpoint, never on “step 47” or a coincidentally identical variable name.

### Try the design against the subset DP

In the original `fast` / `slow` / `gener` session, the same variable name can mean three different things: the generator's local `k`, the size of the fresh domain `K`, or a captured top-level `k`. A flat list of names actively misleads here.

1. Open the mismatch, select the call to `fast`, then select `k` in `return n * k - ans`. Show its actual binding, declaration line and recorded value beside `arr.len` and the domain size if captured. Don't substitute the generator's `k`.
2. Ask for **Last change**. If no initialization of this binding was observed before the call, say **No write recorded before this call**. Don't claim zero means “the input contained zero”. For a later test, a write in a previous test is important evidence.
3. Switch to `slow` on the same case. Pin `cans`, then visit `ans max= cans` across iterations. Seeing `cv` change while `cans` stays at zero is reason to question the brute too.

For a hand-written random loop, record the original program and navigate to the relevant invocation. A fresh domain and a list of masks aren't stdin. Don't invent a serialization or promise isolated call replay until it preserves those values and their identities.

### Patterns to borrow, and where to diverge

| Reference | Keep | Change for contests |
|---|---|---|
| Python Tutor | Adjacent source and state, movement in both directions. | Don't open every nested object. Center the changed cell in a large DP table. |
| [VS Code debugging](https://code.visualstudio.com/docs/debugtest/debugging) | Familiar step names, frames, variables and source markers. | A failed test is enough to start. No launch configuration or breakpoint ceremony. |
| [rr](https://github.com/rr-debugger/rr) | Work backward from an observed bad value. | Expose a source-level **Last change**, not an address or a command language. |

## Empty, slow and interrupted states

| Situation | Message and recovery |
|---|---|
| Preparing | **Recording case 2… Stop**. Leave the editor responsive. No fabricated percentage. A normal Run must not pay recording costs. |
| Compile error | Show the ordinary source diagnostic. Keep the last good recording labeled with its version. |
| Too much history | **Recorded through … · Later steps unavailable.** Keep verified steps, offer a smaller case. If the original run completed, show its verdict separately from the capture limit. |
| Seeking beyond memory | **Reconstructing this visit… Cancel**. Ignore late replies after a new seek, edit or case change. Keep the old position on cancellation. |
| Outcome differs on replay | **Not reproduced**. Show both outcomes and which source, input or runtime changed. Do not merge the histories. |
| Worker unavailable | **Couldn't record this case.** Preserve input and editor state. Offer Retry or ordinary Run. No remote execution fallback. |

Keep recordings local and temporary by default. A trace can contain every private input and intermediate value. Ordinary Share and editor reports must not silently include a trace. Any future export needs an explicit preview and size check.

## Keyboard and small screens

When the timeline has focus, **Left / Right** step, **Home / End** jump to the boundaries. Tab reaches named controls; Enter and Space activate them. Don't intercept arrow keys in text fields or the editor. Keep the existing Run shortcut. Escape closes the topmost transient UI first. Make **Back**, **Next**, **Last change** and **Edit code** reachable without hover or dragging.

On a phone, keep the selected source statement and step controls above a sheet with **Changes**, **Variables**, and **Output**. Expand one array horizontally inside the sheet, never the whole page. Announce one concise update per completed seek, for example “Line 6, third visit, best at 4 changed from 0 to 6.” Use text and shape as well as colour. Never autoplay by default.

## Design and build order

1. **Observe before redesigning.** Give Ryan the one-item case, then his own subset DP. Watch how he finds the offending write with `debug` today. Count reruns and context switches. Ask what he expected to see immediately before that write.
2. **Test two starting points.** On the same prerecorded case, compare opening at the first line with opening at the wrong output. Ask “Why did the answer become six?” Don't say which control to click. Test whether the user can predict what Back will show and tell which source revision is visible.
3. **Prove the missing data path.** Before polishing the viewer, demonstrate a real capture of the loop above. Require source span and visit, invocation and binding identity, exact cell path, before/after values and output mapping. Compare traced and ordinary output, traps and input consumption. If exact cell history is unavailable, don't label whole-array history as cell history.
4. **Review the first release.** Recommend one foreground case, scalar and one-dimensional array history, Back/Next, repeated-line visits, Last change, explicit edit and rerun. Make the failure-to-fix loop work without Stress. Defer general expression evaluation, live breakpoints, side-by-side execution, custom visualizers, persistent traces and full editor protocol support.
5. **After approval, ship one end-to-end path.** Reuse the existing viewer's tested navigation where it fits. Don't duplicate its state machine or materialize a whole matrix at every write. The new engine needs bounded history, cancellation and consistent source mapping. Decide how to reconstruct distant states after measuring real programs.

### Acceptance checks

- On the example, reach the `best[4]` change and the earlier `best[2]` write without stepping through every iteration. Explain the repeated item, edit, rerun the original input and get `3`.
- On a recursive function with shadowed locals, stepping back and forward returns to the same invocation and values. A skipped line never acquires a fabricated value.
- A trap shows only effects that happened. A later failing test keeps earlier test state. A changed program never wears old values.
- Stop while recording or seeking, then run another case. No late reply changes that case. Loading the editor alone does not load a trace worker.
- Repeat with keyboard only, a screen reader and a 360 px viewport. Measure time to the first **correct explanation**, not time spent playing the animation.
- Check the [debugging rules](../../guidelines/debugging-checklist.md) against current code, not historical results. Preserve the 2 s first-diagnostic gate. Measure overhead, memory, initial capture and random seeks separately. Target under 50 ms for a nearby Back step; label and measure slower reconstruction separately.

**Review question:** Would you rather start from the wrong output and ask “what last changed this?”, or from a line you suspect and ask “what happened on each visit?” Support both eventually. Use the observed session to choose the default.
