// expect: E0302
// has: "expected `Subset<B>`, found `()`"
domain B = 0..3
var best: [Subset<B>]Int = -1
best[{}] = 0 // <- here
