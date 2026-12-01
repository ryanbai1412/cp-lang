# Ownership v2: adversarial pass (stage 7, first pass)

| # | Attack | Result | Fix |
|---|---|---|---|
| A1 | `fn mix<T>(a: List<T>, mut b: List<T>)`: `b.push(a[0])` with `a`'s items lent from `zs` and `b`'s from `ys` | hole: `b` would hold lends of `zs` unseen | `T` binds to the union of marks; after the call every `mut` arg whose type mentions `T` lends the union |
| A2 | `List<lent Str>` representation | instances must store pointers | marks are part of the instance key; lowering lays out lent `T` as a pointer; costs extra instances only where lent-bound |
| A3 | generic takes `var s: S` and returns items lent from `s` | dangling | call error: `T` lent from an argument passed to `var` (design 4) |
| A4 | adapter temporary: `xs.filter(p).collect()` | ok: items lent from `xs` through the mark, not from the temporary | none |
| A5 | generator yields a lend of its local buffer | rejected (design 5) | none |
| A6 | closure yielded or passed as fn value (`a_esc_03`, `t21`) | lent closure, so an owned `yields`/result rejects it | none |
| A7 | write-capturing closure stored in a list | rejected: second class | none |
| A8 | two `lends mut` of one list via `at(i)`, `at(j)` | rejected: one `mut` lend per place | disjoint `swap(i, j)` in std |
| A9 | body edit changes marks | impossible: marks come from callee signatures | callee-edit test |
| A10 | moving a generic `T` twice where `T = Int` | rejected at definition (heap-like `T`) | `T: Copy` |
| A11 | `b[0] = x` with `x` lent and `b` longer-lived | must be rejected: index store is a store into `b` | store rule targets the container root, not the place temporary |

Open: A1 needs a grid row (mut arg x lent type argument); A2 needs a lowering design note
and an instance-count estimate.
