// expect: ok, output "14"
// rule: 02.8.1
// input: 7 7
// A table type in a type argument keeps its range element: `read<[Two]7..=7>()` reads a table
// of `7..=7`, not the value range `[Two]7 ..= 7`.
domain Two = 0..2
let a = read<[Two]7..=7>() // <- here
print(a[0] + a[1])
