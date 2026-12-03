// expect: ok, output "3000000000 2000000000"
// rule: 03.1.7
// input: "1000000000 1000000000 1000000000\n"
// A `Prefix` over range-typed elements holds `Int` sums, as a `Fenwick` does.
domain V = 0..3
let a = read<[V]1..=1e9>()
let pre = Prefix(a)
print(pre.fold(V(0)..=V(2)), pre.fold(V(1)..=V(2)))
