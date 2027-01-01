// expect: ok
// rule: 09.2.2 09.3.2
// cpp: readable
// has: "return l0.f0[l1];"
// lacks: "return cpl_cell(l0.f0, l1);"
let j = read<Int>()
let xs = [1, 2, 3]
print(xs[j])
