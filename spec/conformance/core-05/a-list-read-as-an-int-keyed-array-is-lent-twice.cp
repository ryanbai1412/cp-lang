// expect: ok, output "6 6\n2 2"
// rule: 05.3.1
// A list passed where a read-only `[Int]T` is read, as a fn's `self` or a plain param, is lent,
// so the list is still there for the next call.
fn total(self: [Int]Int) -> Int = self[0] + self[1] + self[2]
fn at(xs: [Int]Int, k: Int) -> Int = xs[k]
let a = [1, 2, 3]
print(total(a), total(a))
print(at(a, 1), at(a, 1))
