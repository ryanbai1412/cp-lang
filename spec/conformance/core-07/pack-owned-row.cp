// expect: ok, output "12"
// input: "4\n"
// The top-level loop's private bindings become local after ownership lowering.
// Each finished row can move into the record stored by push.
let n = read<Int>()
var rows: List<(Int, List<Int>)> = []
for i in 0..n:
    var row = List.filled(n, i)
    row[i] += i
    rows.push((i, row))
var saved = 0
for (i, row) in rows: saved += row[i]
print(saved)
