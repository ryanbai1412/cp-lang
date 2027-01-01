// expect: ok, output "1 2 3\n4 5 6\n7 8 9"
// rule: 05.3.5
// input: "3\n"
let n = read<Int>()
domain I = 0..n
var matrix: [I, I]Int = 0
for i in I, j in I: matrix[i, j] = i.ord * n + j.ord + 1
for i in I: print(matrix[i])
