// expect: R0202 (checked)
// rule: 09.3.4 09.4.2
// `-x` follows `overflow` as `a - b` does: with it off, negating the wrapped smallest value wraps
// back to itself; with it on, the same negation traps.
fn one(k: Int) -> Int = if k == 0: 1 else: one(k - 1)
var w = 0
with checks(overflow: off):
    w = 9223372036854775807 + one(3)
    print(-w)
print(-w) // <- here
