// expect: ok, output "1 2 5"
// rule: trace.4
// tool: run
// has: "[line 9] xs, lo < hi, hi = [1, 2], true, 5"
// has: "pair = 2, 5"
// `debug(a, b, c)` logs its values on one line and lends each, so none moves.
var xs = [1, 2]
let (lo, hi) = (2, 5)
debug(xs, lo < hi, hi)
debug(lo, hi, label: "pair")
xs.push(hi)
print(xs)
