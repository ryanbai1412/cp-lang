# Ownership v2: requirements (stage 3)

From the product docs (`handbook/principles.md`, vision, journeys), Ryan's messages and
`evidence.md`. Mechanisms are not requirements; each line is testable.

| Id | Requirement | Test |
|---|---|---|
| O1 sound | No accepted program reads a value a write changed or freed under a live view, or has two live names for one mutable place (mutation XOR access). | dangling-read trap + fuzz (post-p1.7a); grid reject cases |
| O2 signature-complete | A call's legality follows from the callee's signature and the call's types alone; editing a body without changing its signature never changes a caller's errors. Each generic body is checked once. | callee-edit test; per-item query |
| O3 no hidden copies | Every deep copy is written (`.clone()`); nothing O(n) looks O(1). | copy-count pins; `cpl explain` |
| O4 no forced copies | Wherever the value is dead after the use, the code can move it, without writing a copy: items of computed sequences, `pop`, removing from a container, consuming a whole list, building a result from an owned param. | paper rewrite of std: 0 clones whose source is dead |
| O5 contest code stays clean | Typical contest code needs no ownership annotation beyond `mut` at both ends; corpus stays at today's level (44 clones / 58k lines, 0 `lends`). | corpus rewrite count |
| O6 library code stays natural | Generic std algorithms (`min`, `partition`, `collect`, `extend`, `unzip`, graph searches) are written as the obvious loop with no `Clone` bound unless they really duplicate. | std paper rewrite: clones + bounds counted |
| O7 every mode sayable | Signatures can state each mode a body needs: params (read, write, take), results (owned, lent from named params, writable place), yields (owned, lent), closures (owning, lending), and trait methods choose modes per method. | grid: rule x kind x context |
| O8 zero cost | Plain values copy; lends are pointers or erased; a `clone` of a plain type is the value (no instance); generic plain `T` costs what `Int` costs. | instance/fn counters |
| O9 small model | The whole model fits in about six sentences and a table; errors name one rule and offer the fix. | doc review; diag quality metric |
| O10 familiar | Vocabulary from Python/C++/Rust/Swift/Mojo; novelty only where it removes a P0 bug class. | review |
| O11 fast | Analysis linear per body, per item, incremental. | budgets in `design/ownership.md` |
| O12 editor-visible | Each binding's mode is computable per item for hover and inlay hints, at definition time. | LSP cursor cases |

Non-goals (stay inexpressible on purpose): lifetime variables, outlives bounds and region
params on structs (marks name places in scope only, `regions.md`); lent values that outlive
their sources' block; two owners of one mutable value, pointers between nodes (use domain indices).
