// expect: ok, output "8 7 8 7"
// rule: 01.10.1 07.9.8
// input: "8\n"
let n = read<Int>()
// A completed setup loop can also leave a global source stable.
var rows = [[i for i in 0..n]]
for i in 1..n: rows.push([i])
let best = max(row.len for row in rows)!
print(best.val, best.key[n - 1], rows[0].len, rows[0][n - 1])
