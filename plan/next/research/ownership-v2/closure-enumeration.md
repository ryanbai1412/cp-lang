# Closure uses: a systematic enumeration

Status: done (heuristic pass). This replaces [closure-uses.md](closure-uses.md) (a 40-use sample) as the
inventory every closure model is scored against. No model is chosen here;
[closure-scoring.md](closure-scoring.md)'s recommendation is on hold until this is done.

## Why a process, not a list

A list written from memory and a regex scan covers what the writer already thinks of, and nothing
else. It can't tell us when it's finished. This doc defines the space first, then fills it from
independent sources, and measures how complete it is.

## The method

1. **Define the space before collecting.** A grid of independent dimensions (below). Each cell
   ends up with a real use, an error case, or a reason it can't come up.
2. **Mine each source exhaustively, not by sampling:**
   - **Corpus:** every closure site, classified from the compiler's own capture facts.
   - **Std:** every fn-typed parameter and field.
   - **Techniques:** a walk through a contest technique catalog, asking where each one wants a
     closure.
   - **Other languages:** closure idioms and known pain points in Rust, Swift, Kotlin, C++, JS,
     Python and Hylo.
   - **Ideal APIs:** for each std area, the API we'd want, not the one we have.
3. **Saturation:** record which source first produced each category; stop when the last
   sources add nothing new.
4. **Coverage checks:** every corpus closure site maps to a category (measured), and every grid
   cell is filled or justified.
5. **Adversarial pass:** try to write programs that no category covers.

## The grid

Each closure use is a point in these dimensions. Values in *italics* are ones the first
inventory missed.

| Dimension | Values |
|---|---|
| D1 What it captures | nothing · `let` plain · `let` heap · `var` plain · `var` heap · *fn param (an opaque fn value)* · `self` or a field · *another closure or nested fn* · file-body variable · *loop item or a lent local* · *generator local* |
| D2 What it does to each capture | read · write (assign or mutating method) · *move out (consume on call)* · *lend out (its result borrows the capture)* · *forward (passes it to a call)* · call (when the capture is a fn) |
| D3 Where the closure value lives | argument, called only during the call · argument the callee keeps in its result (constructor, lazy view) · local binding · field of a local struct · returned · container element · file-level `let` · *default parameter value* |
| D4 How it's invoked | by the callee, many times · once · recursively by itself · *by another closure* · *mutually recursive with another nested fn* |
| D5 Sharing | one closure · siblings in one call share reads · siblings in one call share a written variable · closure and its owner share a written variable |
| D6 What the owner does between calls | nothing · reads · writes · *moves or ends the variable* |
| D7 Where it's written | fn body · file body · nested fn · lambda in a lambda · method using `self` · *generator* · `@test` |
| D8 How the holder sees its type | concrete closure type through a type parameter · *erased fn type `A -> B` in a field or param* · *two different closures meeting in one type (`if c: f else: g`, a list of handlers)* |

D2 "lend out" and D8 "erased type" were missing from the first inventory entirely. Both change
what a model must support: a sort key `v => names[v]` that returns a `Str` lent from `names`, and
`let f = if c: (x => x + a) else: (x => x * b)`, which needs one type for two closures.

## What each source gave

Counts are heuristic (regex over source, plus a reading of the hits). A compiler-exact pass was
tried and dropped: about half the corpus doesn't check on the new pipeline yet, and the results
didn't justify the time. The 136 files that did check agreed with the regex shape.

**Corpus (1,570 files).**
- About 2,650 lambdas. 1,030 capture nothing, 1,610 capture something, and 480 read a `var`.
- About 1,090 nested fns capture something. 300 write a capture, and in 220 of those the owner
  uses the variable between calls. About 130 are recursive and 74 are passed as values.
- About 47 fn values go into a constructor. In 23, a kept closure reads a variable that changes
  later (the live segment-tree formula).
- Never seen: a returned closure, a container of closures, or a closure that consumes a capture.

**Std (311 fn-typed params and fields)** ([table](#std-inventory)):

| What std does with it | Sites |
|---|---|
| Calls it during the call only | 153 |
| Forwards it to a helper (recursive descents, sort internals) | 72 |
| Keeps it in the value it returns: struct fields, lazy views (`filter`, `map`, `keyed`), graph views (`only`, `weighted`), `Heap(by:)`, sparse tables, `SegTree.of`, `track`, `undoing` | 71 |
| Takes it as an optional `?fn` (`peel(on_remove:)`, `absorb(join:)`) | 11 |
| Captures it in an inner closure (`x => -q(x)`, a table build) | 2 |
| Other | 2 |

**Techniques** (KACTL and cp-algorithms tables of contents) added: an interactive `ask` that
counts queries; a per-layer cost closure capturing the loop variable `k`; iterating or
binary-lifting a fn `f`; annealing with a shared RNG; backtracking that pushes solutions into an
outer list; a rollback log of undo closures; an event-handler table; a precedence table for a
parser; rerooting (`merge`, `add_root`); HLD `for_each_path(u, v, f)`; centroid `process(c)`;
small-to-large with a merge hook; and stress testing (`brute` vs `fast`).

**Other languages** added:
- **Early exit from a callback:** Kotlin inline lambdas and Ruby blocks can `return` from the
  enclosing fn.
- **Bound methods and method references:** `self.key` or `List.len` as a fn value.
- **Partial application.**
- **Recursive lambdas:** C++ needs a Y-combinator, and Rust can't do it.
- **Snapshot capture lists:** Swift's `[x]` and C++'s `[=]`.
- **Two closures mutating one variable:** Rust's best-known `FnMut` pain point.
- **One-shot consuming closures:** Rust's `FnOnce`.
- **The loop-variable capture bug:** JS `var` and Python's late binding.
- **Escaping vs non-escaping as the default:** Swift.
- **Type erasure:** `std::function` and `Box<dyn Fn>` cost.

**Adversarial pass** added mostly error and edge cases (E-rows below).

## The categories

`New` marks categories that [closure-uses.md](closure-uses.md)'s 40 didn't cover. Sources:
c corpus, s std, t techniques, l other languages, a adversarial, i ideal API.

### Passed down and called during the call

| ID | Use | Example | Src | New |
|---|---|---|---|---|
| P1 | Pure key or predicate | `xs.sorted(by: x => -x)` | c s | |
| P2 | Reads `let` data | `ids.sorted(by: i => a[i])` | c s | |
| P3 | Reads a `var` that the owner changes between calls | `check(m)` in a binary search loop | c | |
| P4 | Its result lends from a capture | `ids.sorted(by: i => names[i])` with no `Str` copy | t l | yes |
| P5 | Writes a capture | `xs.each(x => total += x)`, `ask(q)` counting queries | c t | |
| P6 | Several siblings share a written variable | `mo(add:, remove:, answer:)`, `parallel_bsearch` | c s | |
| P7 | Recursive nested fn writing outer state | `fn dfs(v)` with `seen`, `order` | c | |
| P8 | Mutually recursive nested fns | `fn even`/`fn odd`, parser `expr`/`term` | t a | yes |
| P9 | Calls a nested fn | `xs.each(x => dfs(x))` | c | yes |
| P10 | A fn param forwarded down a recursion | segment-tree `right_from(ok)`, `smawk_rec(f)` | s | yes |
| P11 | Captures and calls a fn param | `x => not p(x)`, `c => -q(c)` | s l | yes |
| P12 | Captures a loop variable, per iteration | D&C DP layer `k`: `solve(n, (i, j) => dp[k-1][i] + cost(i, j))` | t | yes |
| P13 | Captures `self` or one field while another field is used | `self.order.sort(by: i => self.key[i])` | c | |
| P14 | Optional callback | `g.peel(on_remove: (u, a) => ...)` | s | yes |
| P15 | Early exit from the enclosing fn | `xs.each(x => if bad(x): return false)` | l | yes |
| P16 | Captures a generator local or a `@test` local | `yield` loop using `x => x + base` | a | yes |

### Kept in a value in the same scope

| ID | Use | Example | Src | New |
|---|---|---|---|---|
| K1 | Named lambda or nested fn as a local | `let low = (i: Int) => ...` | c | |
| K2 | Nested fn passed as a value | `track(add: enter, remove: leave)` | c | |
| K3 | Lazy view keeps the closure and lends the source | `let ev = xs.filter(x => x % 2 == 0)` | s | yes |
| K4 | Structure keeps a pure op | `SparseTable(min)`, `Monoid(0, (x, y) => x + y)` | c s | |
| K5 | Structure keeps a closure that reads live data | `SegTree.of(min, d => turn[d])`, then `turn[d] = ..; refresh(d)` | c s | |
| K6 | Structure keeps closures that write shared state | `Sweep(track(add: enter, remove: leave))` | c s | |
| K7 | Structure keeps a closure, explicit state | `track(state, add: (mut s, x) => ...)` | s | |
| K8 | Structure's comparator reads a `var` | `Heap(by: v => dist[v])` (Dijkstra bug shape) | c l | |
| K9 | Graph view keeps a filter or weight | `g.only(e => alive[e])`, `g.weighted(e => w[e])` | s | yes |
| K10 | Two closures meet in one type | `let f = if c: (x => x + a) else: (x => x * b)` | a l | yes |
| K11 | Default param value | `split: (F, Int) -> (F, F) = (f, _) => (f, f)` | s | yes |
| K12 | Bound method as a value | `xs.map(self.cost)` | l | yes |

### Leaving their scope

| ID | Use | Example | Src | New |
|---|---|---|---|---|
| R1 | Returned, owning its data | `fn rank_of(xs) -> (Int -> Int)` | t | |
| R2 | Returned from a combinator | `compose(f, g)`, `memo(f)` | t l | |
| R3 | Factory capturing params | `by_dist(d)`, comparator factory | t | |
| R4 | Helper returns a structure holding an owning closure | `fn build(n) -> SegTree` with op over a built table | t | |
| R5 | File-level `let` closure in a library module | `let cmp = (a, b) => ...` | a | yes |
| R6 | Per-test closure in a multitest body | built from the test's input, dropped each test | a | yes |

### Containers and owned state

| ID | Use | Example | Src | New |
|---|---|---|---|---|
| C1 | Undo log of closures | `undo.push(() => a[i] = old)` | t l | |
| C2 | Deferred events | `events.push((t, () => ...))` | t | |
| C3 | Handler or operator table | `ops = [(x, y) => x + y, ...]` | t | |
| C4 | Closure owning mutable state | a counter or RNG stream `next()` | t l | |
| C5 | One-shot closure consuming a capture | `let finish = () => out.push(move buf)` | l | yes |
| C6 | Shared RNG across closures | annealing `neighbor`, `accept` | t | yes |

### Must be errors (each needs a clear message)

| ID | Case |
|---|---|
| E1 | A closure writes `xs` while a callee iterates `xs`: `xs.each(x => xs.push(x))` |
| E2 | A callee gets `mut a` and a closure that reads `a`: `f(mut a, () => a.len)` |
| E3 | Re-entrant: a callback queries the structure being updated: `seg.update(i, v => seg.get(j))` |
| E4 | A closure uses a variable after it moved |
| E5 | A closure that borrows outlives its source (returned, or stored past it) |
| E6 | A closure captures a loop item lend and is pushed into an outer list |
| E7 | A closure in a struct captures that struct's own state (self-reference) |
| E8 | A closure passed to another closure writes what the outer one iterates (from closure-model.md) |
| E9 | A JS-style stale snapshot: a captured `var` silently keeps its old value |

## Coverage and saturation

| Source, in order | New categories (of 40) |
|---|---|
| Corpus | 14 |
| Std | 7 |
| Techniques | 12 |
| Other languages | 3 |
| Adversarial | 4, plus E1–E9 |

- **Corpus coverage:** every heuristic corpus bucket maps to a category (P1–P7, P9, P13, K1, K2,
  K4–K6, K8). No corpus closure is left unmapped at this resolution.
- **Grid:** every D1–D8 value has at least one category or E-row. Generator locals (P16),
  file-level library closures (R5) and per-test closures (R6) are the thinnest: one example each,
  no corpus evidence.

## Confidence

- **Positive uses that matter for contest code:** about 90%. The last two sources added 7 of the 40,
  mostly convenience (bound methods, early exit, a library-level `let`), not new ownership
  shapes.
- **Error and edge cases:** about 75%. The adversarial pass was still finding new ones (E3, E6,
  E7).

What would raise it: an exact pass once the corpus checks on the new pipeline, and asking a few
strong contestants for closure habits from their C++ templates.

## Std inventory

`std-closure-sites.tsv` in this directory lists all 311 sites with what std does with each.
