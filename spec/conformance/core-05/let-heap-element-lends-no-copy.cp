// expect: ok, output "28"
// rule: 05.3.5
// input: "8\n"
// Binding the row for a read borrows its buffer.
let n = read<Int>()
let rows: List<List<Int>> = [[], List(0..n)]
let r = rows[1]
print(r.sum())
