# Ownership redesign, step 3: today's rules against the corpus

Draft, 2026-11-30. Chapter 5 has 12 numbered rules (R1 to R12), 57 rule ids, 7 sharp edges,
plus §10a `@cache`, §10b `@bits` and §11 top-level state.

## Headline

1. **Most false positives are the implementation, not the spec.** Of the 7 measured false
   positives, 4 are cases the spec accepts (A2.4, A3.1, A8.1, A12.6): lends kept past their
   last use, and evaluation order not followed. A rule change won't fix those; the checker
   must match R7 and R11.
2. **Two false positives are the spec's own rules:** R05.5.3 (a generic result lends every
   argument holding its `T`: A12.4, A12.7, and std's `Heap` at heap `T`) and R05.10.2 (a
   closure over a local heap `let` can never be returned, even at its last use: A12.5).
3. **The core model is sound.** Every reject case is caught by R2, R7, R8, R9, R10 or R12,
   and no accept case needs a rule deleted from that core.
4. **Complexity sits in the exceptions**, not the core: four ways of keeping a value, two
   constructor rules, two capture modes, per-call lending inference, and effects found
   through bodies.

## Rule by rule

| Rule | Needed by | False positives / sharp edges | P1 (signature says all) | Verdict |
|---|---|---|---|---|
| R1/R2 plain copy, heap move | A9, A10, R4 | edge 6: a record gaining a heap field starts moving (a compile error, never silent) | yes | keep |
| R3 mutable place | everything with `mut` | none | yes | keep |
| R4 params are lent | A4, R5.1, R5.3 | forces `.clone()` to keep a param; decision 91 adds an exception for arrays stored by ctors | yes | keep; replace the decision 91 exception with one stated rule |
| R05.4.4 vs R05.5.2: generated ctors move, custom ctors lend | A9.1, A9.2, A12.6 | two rules for "make a struct"; std's `Heap.new` needed `-> lends` | yes | **simplify**: one constructor rule |
| R5 owned result unless `lends` | R5.1 | none | yes | keep |
| R05.5.3 generic result lends its `T` args, decided per call | `filter(xs, p)` views | A12.4, A12.7, `Heap<List<Int>>`; the one rule "inferred per call" (decision 621) | yes, but over-approximate | **replace**: a generic result is owned unless it says `lends`, like any fn |
| R6 five ways to be lent | all views | edge 2: lent vs owned isn't in the type (`xs.filter(p)` vs `Filter(xs, p)`) | yes | keep; hover must show it |
| R7 lends until last use | A5, A8, R2 | edge 4: an added `print` extends a lend | yes | keep (impl must follow it) |
| R8 where a lent value may be kept (block rule, declared after its sources) | R5.2, R5.3 | edge 5: declaration order matters; `var ys = xs` special case for lent params | yes | **simplify**: drop the order rule if the block rule suffices |
| R9 overlap, proved apart from facts | A2, R3 | R05.8.3 conflicts on every pair of projections | yes | keep (a differentiator) |
| R10 a call touches what its callee touches, at any depth | A4, A11, R6 | the one rule that reads bodies; transitive through top-level `var`s | **no** | **narrow**: top-level `var`s only in the main program; captures stay local to their enclosing fn |
| R11 evaluation order | A1, A2, A8.3 | none in spec; impl ignores it for `min=` | yes | keep (impl must follow it) |
| R12 walking | A5.3, A6.2, R1 | edge 3 (`mut` seen freezes for the value's life), edge 7 (re-walk) | yes | keep |
| R05.10.1 capture: plain by copy, others by reference | A3, A4 | two modes | yes | keep the modes; see R05.10.2 |
| R05.10.2 a by-reference closure is lent, never returned | R6.4 | A12.5 | yes | **change**: a capture at its variable's last use moves in (generalises decision 172) |
| §10a `@cache` | A12.8, A12.9 | interior mutability; a promise checked only by stress | yes | keep |
| §11 top-level state | A11 | R10 through bodies | no | top-level `var` only in the main program |
| generic `T` copies per instance | (none) | 53 std sites | no | done in principle: decision 755, `T: Copy` |

## What step 4 should compare

1. **Tighten today's model:** keep the six-sentence model; apply every "simplify",
   "replace", "narrow" and "change" above. Smallest migration.
2. **Swift-style values plus `inout`:** no stored lends except declared views; every
   container holds owned values; `lends` results only on O(1) views.
3. **Rust-lite:** lent-ness in the type (`&T`-like views) with no lifetimes, so edge 2
   disappears at the cost of surface.

Open question for all three: A12.10, returning a closure over the fn's own `var` (counters,
generators). Today it's rejected; a move-in capture would accept it.
