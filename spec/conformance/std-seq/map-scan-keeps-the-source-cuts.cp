// expect: ok, output "16 8\n4 3"
// rule: 7.4.1
// `a.map(g).scan(op)` folds the mapped view keyed by `a`'s cuts, with no array between.
domain D = 0..3
let a: [D]Int = [3, 1, 4]
let pre = a.map(x => x * 2).scan(+)
print(pre.all, pre.cut(2))
let hi = a.map(x => x).scan(max)
print(hi.all, hi[D(1).l])
