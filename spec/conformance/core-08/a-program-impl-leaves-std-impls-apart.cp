// expect: ok, output "9 3 3 YES"
// rule: 08.1.2
// std's `FromOp` impls for `max` over `T: Bounded` and over `?T` were told apart in std. A
// program's own `impl Bounded` is for its own type, never `?_`, so it leaves them apart.
struct Lv(v: Int)
impl Bounded for Lv:
    @get fn MIN() -> Lv = Lv(0)
    @get fn MAX() -> Lv = Lv(9)
let a: ?Int = None
print(Lv.MAX.v, Monoid<?Int>.of(max).op(a, Some(3)) ?? -1, Monoid<?Int>.of(min).op(Some(4), Some(3)) ?? -1, yes(Monoid<Int>.of(max).id == Int.MIN))
