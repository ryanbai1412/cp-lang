// expect: ok, output "6 10"
// input: "4\n"
// rule: 02.8.2
// Each call reads a single cell through the array's list view.
fn cell(xs: List<Int>, i: Int) -> Int = xs[i]
fn scan(a: [4]Int, n: Int) -> Int:
    var sum = 0
    for i in 0..n: sum += cell(a, i % 4)
    sum

let n = read<Int>()
let a: [0..n]Int = [0..n] i => i
let b: [4]Int = [1, 2, 3, 4]
var total = 0
for i in 0..n: total += cell(a, i)
print(total, scan(b, n))
