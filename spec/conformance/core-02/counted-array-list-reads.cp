// expect: ok, output "6"
// input: "4\n"
// rule: 02.8.2
// Each call reads a single cell through the array's list view.
fn cell(xs: List<Int>, i: Int) -> Int = xs[i]
let n = read<Int>()
let a: [0..n]Int = [0..n] i => i
var total = 0
for i in 0..n: total += cell(a, i)
print(total)
