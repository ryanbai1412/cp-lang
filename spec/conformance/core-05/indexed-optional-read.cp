// expect: ok, output "36"
// rule: 05.3.5
// input: "8\n"
let n = read<Int>()
domain I = 0..n
domain Row = 0..1
let rows: [Row][I]?Int = [Row] _ => [I] i => Some(i.ord + 1)
fn distance(r: Row, i: I) -> Int = rows[r][i]!
var total = 0
for i in I: total += distance(Row(0), i)
print(total)
