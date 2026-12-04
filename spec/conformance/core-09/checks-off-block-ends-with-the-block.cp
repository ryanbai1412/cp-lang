// expect: R0202 (checked)
// rule: 09.4.1
// A `with checks` block's settings end with it: the same operation after the block traps.
fn zero(k: Int) -> Int = if k == 0: 0 else: zero(k - 1)
fn f(big: Int) -> Int:
    with checks(overflow: off):
        print(big * 4)
    big * 4 // <- here
print(f(4611686018427387904 + zero(3)))
