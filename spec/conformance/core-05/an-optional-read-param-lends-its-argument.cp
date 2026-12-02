// expect: ok, output "6 3"
// rule: 05.7.2
// An optional read parameter takes `Some(a)` built for the call: it lends `a`, so `a` is still
// there for the next call.
fn total(a: ?List<Int> = None) -> Int = if let xs = a: xs.sum() else: 0
fn top(a: ?List<Int> = None) -> Int = if let xs = a: xs.max()! else: 0
let a = [1, 2, 3]
print(total(a), top(a))
