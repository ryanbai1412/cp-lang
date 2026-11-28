// expect: R0502 (checked)
// rule: 10.2.2
// input: "1 1 0\n"
// A `Perm<V>` read holds the input to being a permutation: a repeated value traps.
domain V = 0..3
let p: Perm<V> = read() // <- here
print(p)
