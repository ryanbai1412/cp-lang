// expect: ok, output "3\n9223372036854775807\n18"
// rule: 01.8.4
// A full range where a `Range<Int>` is wanted runs from 0 to `Int.MAX`.
struct Whole(r: Range<Int>)
let xs = [5, 6, 7]
print(xs[..].len)
print(Whole(..).r.len)
print(xs[..].sum())
