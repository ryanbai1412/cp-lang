// expect: ok
// rule: 03.2.7
// cpp: readable
// has: "bool f0; int64_t f1;"
// has: "cpl_raw<S1>(cpl_storage_size(l1, INT64_C(16)"
// lacks: "std::bitset"
// lacks: "Bits<"
// lacks: "cpl_raw<bool>"
let n = read<Int>()
domain V = 0..n
var a: [V]?Int = None
let i = read<V>()
a[i] = Some(3)
print(a[i] ?? 0)
