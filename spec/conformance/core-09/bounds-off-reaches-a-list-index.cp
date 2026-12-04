// expect: R0101 (checked)
// rule: 09.3.10 09.1.3
// input: "2"
// `List`'s indexing fns declare `uses checks`, so a user's `with checks(bounds: off)` reaches the
// key check inside `a[i]`: a key `truncate` cut off, still in storage, reads with no trap there,
// and traps again outside the block.
var a = [1, 2, 3, 4]
a.truncate(2)
let i: Int = read()
with checks(bounds: off):
    print(a[i])
print(a[i]) // <- here
