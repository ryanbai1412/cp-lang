// expect: ok, output "3 9223372036854775807\n2 9223372036854775807\n3 -9223372036854775807\n2 -9223372036854775805\n3 9223372036854775806\n2 -9223372036854775807\n1 9223372036854775806 YES YES\n"
// rule: 01.8.4
// A walk whose last value is `Int.MAX` or `Int.MIN` stops there: its step past the last value is never taken, for steps 1, 2, -1 and a step that does not divide the span.
let (hi, lo) = (Int.MAX, Int.MIN)
fn walk(r: Range<Int>) -> (n: Int, last: Int):
    var (n, last) = (0, 0)
    for k in r:
        n += 1
        last = k
    (n, last)
let a = walk(hi - 2..=hi)
let b = walk(hi - 2..=hi by 2)
let c = walk((lo..=lo + 2).rev)
let d = walk(lo..=lo + 2 by 2)
let e = walk(hi - 7..=hi by 3)
let f = walk((lo..=lo + 4 by 3).rev)
print(a.n, a.last)
print(b.n, b.last)
print(c.n, c.last)
print(d.n, d.last)
print(e.n, e.last)
print(f.n, f.last)
print(List(hi - 1..).len, (hi - 1..).last!, yes(hi.wrapping_add(2) == lo), yes((hi - 1).wrapping_add(1) == hi))
