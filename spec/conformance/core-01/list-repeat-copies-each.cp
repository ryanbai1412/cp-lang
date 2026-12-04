// expect: ok, output "1 2 1 2 0 | 1 0 0 | 0"
// rule: 01.11.1
// `[x] * n` repeats a list's elements, each a copy of its own, so pushing onto one cell of
// `[[]] * 3` leaves the others empty; a negative count gives `[]`.
let xs = [1, 2] * 2
let none = [7] * -1
var rows = [List<Int>()] * 3
rows[0].push(5)
print(xs, none.len, "|", rows[0].len, rows[1].len, rows[2].len, "|", ([0] * 0).len)
