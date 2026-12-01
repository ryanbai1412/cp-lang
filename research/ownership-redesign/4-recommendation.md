# Step 4: which proposal

Draft, 2026-11-30.

| | A: tighten | B: values + `inout` | C: Rust-lite |
|---|---|---|---|
| Model | 6 sentences | 4 sentences | 6 sentences + lent types |
| Corpus false positives fixed | all 7 | all 7 | all 7 |
| New rejects of good CP code | none | stored closures over tables, stored views | none |
| P1 (signature says all) | yes for libraries | yes | yes |
| Sharp edges | 6 | 3 | 5 |
| Hidden copies users must write | fewer than today | more (closures that own tables) | same as A |
| Migration | small | large | medium |
| Surface added | none | none | lent types, `lends struct` |

**Recommendation: A**, borrowing B's move-in rule for stored or returned closures (A3).
The corpus says the core model is right and most of the pain is implementation bugs. B is
simpler on paper but rejects the most common CP pattern after loops: a structure built over
a closure that reads your array. C fixes hover at the cost of a second kind of struct, which
decision 141 already rejected.

## Decisions for Ryan

1. A, B or C.
2. If A, each change on its own: A2b vs A2a (generic results: lend only at non-plain type arguments, or owned unless `lends`), A3 (last-use
   captures move in), A4 (drop R8's order clause), A5 (top-level `var` only in the main
   program).
3. Whether a returned closure may **write** its moved state (counters, stateful generators):
   today and under A, no.
