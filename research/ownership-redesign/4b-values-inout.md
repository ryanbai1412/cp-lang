# Proposal B: Swift-style values plus `inout`

Draft, 2026-11-30. Lends exist only as arguments for the duration of a call, and as results of
declared O(1) views. Nothing else may hold a lend.

## Model in four sentences

1. A variable owns its value; plain values copy, heap values move, `.clone()` copies.
2. An argument is lent for the call (`mut` = `inout`); a callee never keeps it.
3. A view (`a[l..r]`, `.filter`, `.map`, `rows[i]`) is lent from its source until its last
   use and may only be bound by `let` or passed on; it can't go into a struct, container or
   closure that outlives the statement.
4. A closure that is stored or returned **moves** its heap captures in; a closure passed as
   an argument borrows them for the call.

## Changes from today

| Today | B |
|---|---|
| R6: five ways to be lent, incl. structs with lent fields and stored closures | two: arguments and views |
| R8: lent values may be stored in same-block storage | never stored |
| `var st = SegTree(pick.opt(), ..)` where `pick` reads `ws` | `pick` must own `ws` (move or `.clone()`), or `SegTree` takes the op per call |
| `Filter(xs, p)` lent or owned by what built it (sharp edge 2) | a struct is always owned; only view results are lent |
| R05.5.3 per-call lending | gone: generic constructors always own (`MinCount(v)` moves `v`) |
| R10 effects through captures | per call only, same as A |

## Score

| Criterion | Result |
|---|---|
| Corpus | rejects A5.2-style chains stored in a struct, std views stored in fields, `SegTree` over a closure reading a local table (common: decision 79, RMQ by index); ~15–25 std types and many ports change |
| Simplicity | best: 4 sentences, sharp edges 7 → 3 |
| P1/P2 | holds fully |
| Errors | simplest to explain |
| Speed | risk: stored closures that read a big table must own it, so contestants write `.clone()` (G4 cost) or std grows per-call op parameters |
| Migration | largest: std adapters (`Filtered`, `Mapped`, graph views) become owned or call-scoped; segtree/sparse-table ops by index need restructuring |

## Risks

The CP pattern "build a structure over a closure that reads my array" is everywhere (segment
trees by index, comparators stored in heaps). B makes it a move or a copy.
