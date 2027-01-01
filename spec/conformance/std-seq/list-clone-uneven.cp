// expect: ok, output "7 9 0 0"
// input: "128"
// rule: 05.3.5
// Only the first row holds storage. Copying it to fill every slot costs n².
let n = read<Int>()
var rows: List<List<Int>> = List.filled(n, [])
rows[0] = List.filled(n, 7)
var other = rows.clone()
other[0][0] = 9
let empty: List<Int> = []
print(rows[0][0], other[0][0], other[n - 1].len, empty.clone().len)
