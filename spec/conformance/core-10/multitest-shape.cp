// expect: ok, output "16\n15"
// rule: 10.1.1 10.2.1
// input: "2\n3\n1 2 3\n1\n5\n"
let base = 10
@!multitest
let n: 1..=100 = read()
let a = read<[n]Int>()
print(a.sum() + base)
