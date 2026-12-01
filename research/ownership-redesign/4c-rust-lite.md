# Proposal C: Rust-lite, lent-ness in the type

Draft, 2026-11-30. Keep today's rules, but a lend is visible in the type: `View<T>`-style lent
types and `lends struct` declarations, still with no lifetimes (lends stay second class and
end at last use).

## Changes from today

| Today | C |
|---|---|
| Lent vs owned is a mode, not a type (decision 141, sharp edge 2) | A struct that may hold a lend is declared `lends struct Filter<S>`; a lent param type is written `&S`-like where stored |
| `Filter(xs, p)` owned, `xs.filter(p)` lent | `Filter` is always a lent type; an owned filter is a different type |
| R05.5.3 per-call lending | gone: a result type says whether it is lent |
| Generic `T` storage | `T: Copy` as in A |

## Score

| Criterion | Result |
|---|---|
| Corpus | same as A |
| Simplicity | rules about where lends go move into types; adds a second kind of struct and a lend type spelling (the W4 design decision 141 removed) |
| P1/P2 | holds fully; lent-ness is in signatures by construction |
| Errors | type errors instead of ownership errors for storing a lend |
| Speed | same as A |
| Migration | every std adapter and view gains a lent type; user code that names those types changes |

## Risks

Ryan chose against a second kind of struct in decision 141. C buys hover clarity and removes
per-call inference at the cost of the surface the vision asks us to avoid.
