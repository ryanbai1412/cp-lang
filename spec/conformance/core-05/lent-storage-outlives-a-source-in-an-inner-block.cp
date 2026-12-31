// expect: E0603
// rule: 05.7.8
// Storage may come before its source only in the source's own block (decision 760): `a` dies at the end of the `if`, while `ps` outlives it.
let n = read<Int>()
var ps: List<List<Int>> = []
if n > 0:
    var a = [3, 1, 2]
    ps.push(a[0..2]) // <- here
print(ps.len)
