// expect: ok, output "108"
// rule: 05.3.5 07.1.3
// input: "8\n"
// Another function can replace this global between reads.
let n = read<Int>()
var rows: List<(id: Int, values: List<Int>)> = []
fn install():
    rows.push((1, List(1..=n)))
install()
var total = 0
for i in 0..n:
    total += rows[0].id + rows[0].values.len + rows[0].values[i]
print(total)
