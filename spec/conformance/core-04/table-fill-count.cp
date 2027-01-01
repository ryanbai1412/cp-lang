// expect: ok, output "3 9 42"
// rule: 01.8.2 04.2.11
// input: "3 42\n"
// The fill and the walk share the evaluated bound, even when it reads input.
let row = [0..read<Int>()] i => i
domain I = 0..row.len
let grid = [I, I] (i, j) => row[Int(i)] + row[Int(j)]
print(row.len, grid.len, read<Int>())
