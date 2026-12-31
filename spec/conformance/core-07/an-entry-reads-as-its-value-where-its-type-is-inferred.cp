// expect: ok, output "20\n9\n18\n9\n0 1 2 3 4 5 6 7 8"
// rule: R06.4.12
// An entry given where its type is still to infer reads as its value (decision 810): a type
// parameter's argument, an `if` whose branches decide its type, and an open
// range's end.
let a = [5, 9, 2]
let e = a.max()!
print(sum((if x < 3: x else: e) for x in a))
fn g<T: Ord + Clone>(xs: List<T>) -> T = xs[0].clone()
print(g([e]))
fn h<T: Add>(x: T) -> T = x + x
print(h(e))
print(max((if x > 6: e else: x) for x in a)! + 0)
print([i for i in ..e])
