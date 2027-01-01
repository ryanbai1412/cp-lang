// expect: ok, output "2 1 22\n3 2 33\n4 4 54\n7 1 25\n10 3 48\n11 0 21\n12 4 62"
// rule: R07.9.11
var calls = 0
fn visit(x: Int) -> Int:
    calls += 1
    10 * x + calls
let xs = [1, 2, 3, 4, 5].map(visit)
let pairs = zip([9, 8, 7], xs)
let a = pairs.find(p => p._1 > 20)!
print(calls, a.key, a.val._1)
let b = pairs.rev.find(p => p._1 > 20)!
print(calls, b.key, b.val._1)
let c = xs.items.rev.find(p => p._1 > 20)!
print(calls, c.key, c.val._1)
let d = xs[1..4].min()!
print(calls, d.key, d.val)
let e = xs[1..4].rev.max()!
print(calls, e.key, e.val)
let f = xs.rebase.first!
print(calls, f.key.ord, f.val)
let g = xs.rebase.rev.first!
print(calls, g.key.ord, g.val)
