// expect: ok, output "-1 YES 2 0 1 -1 2 0:0 1:3 2:4 3:6\n6 5 3 0"
// rule: std.prefix.scan
// A `Prefix` walks its n + 1 folds keyed by cut, from the empty prefix, so the folds take `min`,
// `any`, `inversions` and a comprehension with no loop that pushes them by hand; a suffix table
// walks the fold right of each cut, in key order.
let a = [1, -2, 3]
let s = a.scan(+)
domain I = 0..3
let b: [I]Int = [3, 1, 2]
let walked = [t for t in s]
let keyed = ["{c}:{t}" for (c, t) in b.scan(+).items()]
print(s.min()!, yes(s.any(t => t < 0)), inversions(s), walked, keyed)
print([t for t in [1, 2, 3].rev.scan(+)])
