// expect: R0101 (checked)
// rule: 07.2.7
// input: "4\n"
domain V = 0..5
let a: [V]Int = [10, 20, 30, 40, 50]
let k = read<Int>()
let w = a[V(1)..V(3)]
print(w[V(1)..V(k)].len) // <- here
