// expect: ok, output "9 18"
// rule: 05.3.5 05.10.1
// A concrete slice parameter keeps its borrowed storage through both
// the default identity closure and an explicit captureless closure.
use std.seq.Slice
fn total(xs: Slice<List<Int>>) -> Int = xs.sum()
fn doubled(xs: Slice<List<Int>>) -> Int = xs.sum(x => 2 * x)
let xs = [1, 2, 3, 4]
let tail = xs[1..]
print(total(tail), doubled(xs[1..]))
