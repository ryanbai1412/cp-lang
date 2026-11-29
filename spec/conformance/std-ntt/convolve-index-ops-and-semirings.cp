// expect: ok, output "11 10\n1 1 1\n1 3 4 10\n0 1 3 5 8\n1 1 1"
// rule: std.ntt.convolve
// Bitwise `on:` ops go through their transforms and agree with the plain loop; `subset` is an
// `IndexOp`; a `min`-plus `shape: Both` merge agrees with the O(n m) loop. A fn op lands
// over `a.len + b.len - 1` entries, so the bitwise ops are checked against the n-entry loop.
use std.ntt.{subset}
fn by_loop(a: List<Int>, b: List<Int>, at: (Int, Int) -> Int) -> List<Int>:
    var w = List.filled(a.len, 0)
    for i in 0..a.len:
        for j in 0..b.len: w[at(i, j)] += a[i] * b[j]
    w
let a = [3, 1, 4, 1, 5, 9, 2, 6]
let b = [2, 7, 1, 8, 2, 8, 1, 8]
print(convolve([1, 2], [3, 4], on: ^))
print(
    Int(convolve(a, b, on: ^) == by_loop(a, b, (i, j) => i ^ j)),
    Int(convolve(a, b, on: |) == by_loop(a, b, (i, j) => i | j)),
    Int(convolve(a, b, on: &) == by_loop(a, b, (i, j) => i & j)),
)
print(convolve([1, 2, 3, 4], [1, 1, 1, 1], on: subset))
print(convolve([0, 1, 3], [0, 2, 5], over: Semiring(min, +), shape: Curved.Both))
let x = [0, 1, 3, 6, 10]
let y = [0, 0, 2, 5]
print(
    Int(convolve(x, y, over: Semiring(min, +), shape: Curved.Both) == convolve(x, y, over: Semiring(min, +), shape: Curved.Neither)),
    Int(convolve([5, 4, 2], [3, 3, 0], over: Semiring(max, +), shape: Curved.Both) == convolve([5, 4, 2], [3, 3, 0], over: Semiring(max, +), shape: Curved.Neither)),
    Int(convolve([1, 2, 3], [4, 5, 6], cyclic: true) == [31, 31, 28]),
)
