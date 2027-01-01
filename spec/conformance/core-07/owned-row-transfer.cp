// expect: ok, output "6"
// input: "3\n"
// Only the last yield can give the consumer the original buffer.
struct Row:
    cells: List<Int>

fn rows(n: Int) -> yields Row:
    let row = Row(List(0..n))
    yield row
    yield row

let n = read<Int>()
var total = 0
for row in rows(n): total += row.cells.len
print(total)
