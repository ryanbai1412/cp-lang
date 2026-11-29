// expect: ok, output "4\n5\n6\n7\n0 YES\n2\n18446744073709551614\n18446744073709551615\n3\n3 4 5 6\n6 5 4 3\nYES NO\n3 6\n5\n18446744073709551613 18446744073709551614 18446744073709551615\n18446744073709551609 12345678901234567\n-1000000000000000000000000000000 999999999999999999999999999998 6 YES NO\n999999999999999999999999999998 999999999999999999999999999998\n42\n 0 4 8\n8 0"
// rule: 01.8.4
// `Discrete.range` builds a `U64` or `I128` range as a `WideRange`, which holds its last value, so
// it reaches the greatest, and searches the whole of `I128` without its `len`.
use std.ranges.{Discrete}
fn mk<T: Discrete>(lo: T, hi: T, through: Bool, by: Int) -> T.Range = T.range(lo, hi, through, by)
let r = mk(U64(0), U64(3), true, 1)
print(r.len)
for x in mk(U64(5), U64(8), false, 1): print(x)
let e = mk(U64(4), U64(4), false, 1)
print(e.len, yes(e.is_empty))
let top = mk(U64(-2), U64(-1), true, 1)
print(top.len)
for x in top: print(x)
print(mk(U64(1), U64(10), true, 1).first_true(x => x >= U64(3))!)
let s = mk(U64(3), U64(6), true, 1)
print(s)
print(s.rev)
print(yes(s.contains(U64(6))), yes(s.contains(U64(7))))
print(s.first!, s.last!)
print(s.nth(2))
print(List(mk(U64(-3), U64(-1), true, 1)))
let all = mk(U64(0), U64(-1), true, 1)
print(all.first_true(x => x >= U64(-7))!, all.last_true(x => x <= U64(12345678901234567))!)
let big = I128(10) ** 30
let w = mk(-big, big, true, 7)
print(w.first!, w.last!, w.first_true(x => x >= I128(5))!, yes(w.contains(w.last!)), yes(w.contains(I128(0))))
print((w by 3).last!, w.rev.first!)
let m = mk(-(I128(1) << 126) * I128(2), (I128(1) << 126) - I128(1) + (I128(1) << 126), true, 1)
print(m.first_true(x => x >= I128(42))!)
print(List(mk(I128(10), I128(0), false, 1)), List(mk(I128(0), I128(10), false, 4)))
print(List(mk(I128(0), I128(10), false, 4).rev by 2))
