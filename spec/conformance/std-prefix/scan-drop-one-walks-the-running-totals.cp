// expect: ok, output "4 1 1\n1 0 2 0 0\n1"
// rule: std.prefix.scan
// Walking a scan includes the empty prefix, so equal prefix sums count zero-sum subarrays with
// no extra 0; `.drop(1)` walks the n running totals, and a search's key is a cut.
let a = [1, -1, 2, -2, 0]
let p = a.scan(+)
let c = Counter(p)
print(c[0], c[1], c[2])
print([t for t in p.drop(1)])
print(Int(p.max()!.key) - 2)
