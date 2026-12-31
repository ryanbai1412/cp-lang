// expect: ok, output "2 1 0\n2 3"
// rule: std.bag.SortedSet.range std.seq.count_in
// A range of positions where `Bounds` is wanted (decision 812): a literal over cuts (`c.r..`, keys after `c`) and a `Range<Int>` value each give the bounds of their first and last positions.
domain I = 0..6
let s = SortedSet<I>.of([I.nth(1), I.nth(3), I.nth(5)])
let c = I.nth(1)
let last = I.nth(5)
print(s.range(c.r..).len, s.range(c.r..I.nth(4).r).len, s.range(last.r..).len)
let held: Range<Int> = 2..5
let b = [1, 2, 4, 4, 5]
print(SortedSet.of([0, 2, 3, 5]).range(held).len, b.count_in(held))
