// expect: ok
// rule: 07.9.6
// cpp: readable
// has: "?l0.f0:l0.f1"
// has: "?l0.f1:l0.f0"
// lacks: "// each"
// lacks: "// iter"
// A range's own `min()` and `max()` are O(1) (R07.9.6), so the C++ computes them from the ends; a walk of 1e18 values only finishes when the optimizer folds it away.
let r = 1..=1e18
print(r.min()!, r.max()!)
