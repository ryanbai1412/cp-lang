// expect: ok, output "1 7 3\n14 5"
// rule: 05.3.3
// An element is a place, so a call can be lent it, in a fn that has the list lent and at top level.
fn add(mut x: Int, d: Int): x += d
fn bump(mut a: List<Int>, i: Int): add(mut a[i], 5)
var xs = [1, 2, 3]
bump(mut xs, 1)
print(xs)
var ys = [4, 5]
add(mut ys[0], 10)
print(ys)
