# Diagnostics and quick fixes

| | |
|---|---|
| Kind | Design (target) |
| Owner | diag, site |
| Status | Draft for Ryan's review |

An error answers three questions (principles: "every checked operation answers three
questions"): what is wrong, why, and what to write instead. A learner should fix it from the
message alone, usually with one click.

## What good looks like

`print(r.dist[1])`, where `r.dist[1]` is `?Int`:

```text
error: `r.dist[1]` may be None, and `print` can't show a missing value
  4 | print(r.dist[1])
    |       ^^^^^^^^^ ?Int: Some(distance) or None if 1 is unreachable
fix: print(r.dist[1] ?? -1)      ← quick fix, the default the learner picks
fix: print(r.dist[1]!)           ← traps if None
explain: E0606 ↗
```

Today it says "`?Int` does not implement `Show`": true, but names a trait instead of the
learner's situation.

## Worked examples

**1. A situation error (the optional): above.**

**2. A foreign habit: `for (int i = 0; i < n; i++)`**

```text
error: CP Lang loops over a range: `for i in 0..n:`
fix: for i in 0..n:
explain: loops in CP Lang (guide) ↗
```

**3. A trait the user can't see: `dijkstra(g, ...)` where `g: [V]List<V>` has no weights**

```text
error: `dijkstra` needs weighted arcs, but `g` is `[V]List<V>` (arcs without a weight)
  `dijkstra`'s parameter `g` is `G`, where `G: WeightedNext<V, W>`
fix: bfs(g, from: [s])                     for unweighted shortest paths
fix: Graph.directed(es) with (u:, v:, w:) edges
```

**Is three enough?** No: the top ~50 codes by playground frequency each need a golden with
its fix; these three are the patterns (situation, habit, bound). Each pattern is also a
rule above, so a new code fits one.

## Rules

1. **Lead with the situation in the learner's words**, not the trait or rule that failed.
2. **Point at the smallest span** that is wrong, and label the type there.
3. **Every common error has a fix** as a quick fix; when several are plausible, list them,
   safest first. Accepting one never adds an error.
4. **Foreign habits are named** (`a.size()` → "CP Lang writes `a.len`"; `for (int i...`), from
   the habits corpus.
5. **Why? links** to the error's page, which has a minimal example, the fix and the rule.
6. **One error per cause**: no cascades; a follow-on error is suppressed.
7. **Same text everywhere**: CLI, editor squiggle, playground (editor.md "One answer").

## Prior art

- Elm: first-person, situation-first messages with the fix spelled out.
- Rust: labelled spans, `help:` with machine-applicable suggestions, `rustc --explain`.
- TypeScript: quick fixes for missing imports and optional chaining.

## Gap from today (2026-12-31)

- Optional-in-`print` names `Show` (logged in the polish ledger).
- Fix coverage of the top ~50 codes isn't measured; the error-to-fix rate isn't tracked.
- The foreign-habit corpus (~500 lines) is an idea, not a suite.
