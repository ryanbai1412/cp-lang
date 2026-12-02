// expect: ok, output "10"
// rule: 05.6.1 05.5.3
// A result lent through a recursive pair is lent from whichever fn the marking starts at.
domain V = 1..=4
fn there<T>(x: T, n: Int) -> lends T = if n == 0: x else: back(x, n - 1)
fn back<T>(x: T, n: Int) -> lends T = there(x, n)
let a = [V] v => Int(v)
print(there(a[..], 3).sum())
