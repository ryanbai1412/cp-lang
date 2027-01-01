// expect: ok, output "28"
// input: "8\n"
// rule: 02.8.2 05.3.1
// The inferred array domain carries the dynamic length of the viewed list.
fn cell<D>(xs: [D]Int, i: Int) -> Int = xs[D.nth(i)]
let n = read<Int>()
let xs = List(0..n)
var total = 0
for i in 0..n: total += cell(xs, i)
print(total)
