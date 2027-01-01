// expect: ok
// rule: 13.2.9 02.8.5
// cpp: readable
// has: "cpl_raw<int64_t>(cpl_storage_size(l1, INT64_C(8)"
// lacks: "alloca("
// lacks: "int64_t b["
let n = read<Int>()
domain V = 0..n
var b: [V]Int = 0
let i = read<V>()
b[i] = 4
print(b[i])
