# Proposal A: tighten today's model

Draft, 2026-11-30. Keep the six-sentence model (values; plain copy, heap move; params are
lends; built-from-lend is lent; a live lend freezes its sources; a call is one access). Change
only the rules step 3 found wrong, leaking or redundant.

## Changes

| # | Today | After | Fixes |
|---|---|---|---|
| A1 | Generic `T` copies per instance (R05.2.2 in code) | A generic body is checked once; `T` holds storage unless `T: Copy` (decisions 755, 756) | 53 std sites, the post-link checker |
| A2 | R05.5.3: a result whose type mentions `T` lends every heap argument holding `T`, decided per call | **A2b (recommended):** keep the per-call rule, but an argument is lent only when the type argument it carries is non-plain at that call. `Acc<Int>.top()` and `Comb<ModInt>.choose()` lend nothing; `Heap<List<Int>>.top()` still lends the heap. **A2a (alternative):** a bare-`T` result is owned unless it says `-> lends T` | A12.4, A12.7 |
| A3 | R05.10.2: a closure capturing a local heap value or `var` by reference is lent, never returned | A capture at the variable's **last use** moves into the closure, which then owns it (decision 172's last-use move, applied to captures). The closure is owned and may be returned or stored | A12.5; A12.10 for read-only captures |
| A4 | R8: lent storage must be declared **after** its sources (sharp edge 5) | Delete the order clause. With no destructors (R02.6.2) and lends ending at last use (R7), the same-block rule already guarantees no lent value outlives a source | sharp edge 5 |
| A5 | §11 and R10: any module may have top-level `var`s; a call touches what its callee writes at any depth | Top-level `var` only in the main program. Library fns then touch only their arguments and captures, which the signature or enclosing fn shows. R10's call-graph pass runs within the main file only | the one P1 leak in libraries |
| A6 | R7/R11 implementation lags the spec | No rule change; the checker must end lends at last use and order `a[i] min= a[j]` as R11 says. Add A2.4, A3.1, A8.1 as conformance cases | 4 of the 7 false positives |

## What stays

R1 to R4, R5, R6, R7, R9, R11, R12, capture modes (R05.10.1), `lends` / `lends(x)` /
`lends mut`, `@cache`, `@bits`, generated and custom constructor rules.

## Score

| Criterion | Result |
|---|---|
| Corpus | all A and R items as labeled; A12.10 accepted only if the closure reads its moved state (writes need a `mut` closure, out of scope) |
| Simplicity | 12 rules → 12, minus one clause (A4) and one exception narrowed (A2); sharp edges 7 → 6 |
| P1 | holds for every library fn; R10 bodies only inside the main program |
| P2 | per item; post-link checks nothing |
| Errors | unchanged messages; new: "this returns a `T` read from `self`; `.clone()` it or declare `-> lends T`" |
| Speed | unchanged; A3 removes a `.clone()` users wrote to return closures |
| Migration | A2b: no signature changes. A2a: 344 std fns return a bare type parameter; of the 130 one-line ones, 44 return an element or parameter directly, so about 100–150 would gain `-> lends`. Both: `T: Copy` on a few fns, rewrites already under way for 755. Corpus: a handful |

## Risks

- A2b stays conservative at heap `T`: `let x = h.pop()!; h.push(y)` on a `Heap<List<Int>>`
  is rejected though `pop` moves its result out. A2a fixes that but costs ~100–150 `lends`
  annotations, the cost decision 621 rejected for 27. A later `-> own T` marker could cover
  the few moving fns (`pop`, `take`) without the mass annotation.
- A4 soundness: R8's order clause guards storage outliving a source. With no destructors
  (R02.6.2), lends ending at last use (R7), and the same-block clause kept, a holder declared
  before its source can't observe the source after it changes: R7 already freezes the source
  while the holder is alive, and loops put the two in different blocks, which the block
  clause covers. Handbook line 227 ("declared after `ws`, so it dies first") is the one
  explanation that changes.
- A3 makes "where a variable is last used" decide whether a closure owns it. That's already
  the rule for `x = y` (decision 172), and hover can show "moves `base` in".
