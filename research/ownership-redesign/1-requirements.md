# Ownership redesign, step 1: requirements

Status: draft for Ryan, 2026-11-30. Steps: 1 requirements (this), 2 idiom corpus,
3 score today's rules, 4 two or three proposals plus a recommendation, picked together.

## The goal, as the handbook states it

"Rust's guarantees with Python's surface: no undefined behaviour and no aliasing bug can be
written, and a typical contest program never mentions ownership at all."
(`handbook/language/ownership.md`). Vision: "we don't want safety at the cost of constantly
fighting the compiler"; safety "should follow naturally from the program".

## G. Guarantees (must hold for every accepted program)

| # | Guarantee | The C++/Python bug it removes |
|---|---|---|
| G1 | No use after move, no dangling reference | `int &first = v[0]; v.push_back(4);` |
| G2 | No write under a live view; no access under a live `mut` lend | `for (int x : v) v.push_back(x);` |
| G3 | A callee's closure never sees state the call is changing | a `sort` comparator reading the array being sorted |
| G4 | No hidden O(n) copy; the only deep copy is `.clone()` | `vector<int> best = rows[i];` |
| G5 | No shared mutation through two names | Python `dp = [[0] * m] * n`, `b = a` |
| G6 | Zero run-time cost: every ownership rule is static | |
| G7 | Emitted C++ never aliases two `mut` places and never keeps a reference past its source | UB when trap checks are compiled out |

## P. Design principles (must hold for the rules themselves)

- **P1 Signature says everything.** Whether a call is accepted, and what it lends, follows from
  the callee's signature. Changing a body without changing its signature never changes what
  callers may do. Every exception is listed, named and visible on hover.
- **P2 Checked once per body, before link.** Ownership errors come from one per-item check,
  so the editor shows them as you type. Whole-program stages never reject code.
- **P3 Generic bodies are checked once against their bounds**, never per instance.
- **P4 Every error is one sentence** that names the two things in conflict and offers a fix
  (`.clone()`, move a line, `swap`, `take`). No internal names (`$rhs1`).
- **P5 Roughly linear analysis**, per the principle that compile speed beats exotic analysis.
- **P6 Annotations live in library signatures.** Contest code writes `mut` at call sites
  and nothing else. Library signatures may say `lends`, `T: Copy` and `mut`.
- **P7 Few rules, few exceptions.** A contestant holds the model in a handful of sentences;
  each sharp edge is a cost to justify.

## A. Must accept (contest idioms; the corpus in step 2 makes each concrete)

1. DP tables filled and read in loops, including `dp[i] = dp[i - 1] + dp[i - 2]`.
2. In-place element work: `swap(mut a[i], mut a[j])`, `a[i] += a[j]`, `a[i] min= a[j]`.
3. A nested `dfs` that reads and writes the enclosing fn's arrays (`low`, `seen`, `order`).
4. Closures passed to std (`sort(by:)`, `bisect`) that read other locals.
5. Views and iterators (`a[l..r]`, `xs.filter(p)`) used while nothing writes their source,
   with a lend ending at its last use.
6. Walking `g[u]` while writing `dist`; pushing to one list while reading another.
7. Std containers at heap element types (`Heap<List<Int>>`, `Map<Int, List<Int>>`), with
   `pop`, `swap`, `take` and replace operations.
8. `m[k] += 1` and `let p = mut m[k]` on maps and counters, and writes to the map after `p`'s
   last use.
9. Building structs and tuples from parts by moving them in; returning them.
10. Multitest: per-test state reset, shared precomputation.
11. Top-level `var`s in the main program, written by its fns.
12. Library code: generic containers, algebra (`Monoid`, lazy tags), graph algorithms whose
    bodies are written once for any element type.

## R. Must reject (the bugs we promise to catch)

1. Pushing to a list while iterating it.
2. Holding an element or view across a write to its container.
3. A `mut` lend and any other access to the same place in one call, unless provably apart.
4. Using a value after it moved.
5. Returning or storing a view past its source.
6. A callee's closure argument touching what the call writes (G3).

## Not requirements (decided elsewhere, or open)

- `@cache` fields (interior mutability with a promise) and shared nodes in a held arena
  (decision 519): kept as they are unless a proposal needs to touch them.
- Generator semantics (R12): in scope only where they interact with lends.

## What today's rules cost (evidence for step 3)

- Spec chapter 5 is 1,124 lines; about 25 numbered rules and exceptions; 7 listed sharp edges.
- Body-dependent rules: R10 (a call touches what its callee writes, at any depth) and the
  per-instance treatment of type parameters (being replaced by `T: Copy`, decision 755).
- False positives found this week, all in the per-item check:
  - A lender cell (`let p = mut m[k]`) stays lent to the end of its block, not to `p`'s last
    use, so `Counter.add` and `low[p] min= low[u]` in a nested fn are rejected.
  - Any fn returning `T` lends every argument whose type mentions `T` (R05.5.3), so
    `Comb.choose` lends `self` and `m.reversed(x)` lends `m`.
  - A closure capturing a local heap `let` can't be returned even at that `let`'s last use
    (`Flip.op`, `poly`, `persistent`).
- Two checkers that disagree (doc 1 of the step-back).
- Ownership decisions to revisit: 91, 128, 141, 144, 172, 442, 471, 548, 621, 5.10.

## How step 4 proposals will be judged

| Criterion | Measure |
|---|---|
| Corpus | accept and reject sets, false positives and misses |
| Simplicity | rules, exceptions and sharp edges; length of the contestant-facing model |
| P1/P2 | which facts come from bodies; per-item checkable |
| Errors | one-sentence message with a fix for every reject case |
| Speed | C++ the plan can emit (copies, references, `__restrict`) |
| Migration | std and corpus lines that must change |

## Questions for Ryan

1. Top-level `var`s only in the main program (none exist in std today)?
2. Is "a typical contest program never mentions ownership" still the bar, beyond call-site `mut`?
3. May std's public APIs change where a proposal needs it (e.g. `pop`/`take` shapes)?
