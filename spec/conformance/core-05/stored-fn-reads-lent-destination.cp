// expect: E0602
// rule: 05.10.3 05.10.4
// Passing a closure counts its captures for the whole call, even to a storing method.
var hs: List<Int -> Int> = []
fn even(x: Int) -> Int = if x == 0: 1 else: hs[1](x - 1)
fn odd(x: Int) -> Int = if x == 0: 0 else: hs[0](x - 1)
hs.push(even) // <- here
