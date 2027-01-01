// expect: ok, output "14"
// rule: 05.3.5
// input: "4\n"
// copies: 0
// The caller owns the row. Each loop turn borrows it for both reads.
fn sum(a: List<List<Int>>, n: Int) -> Int:
    var total = 0
    for i in 0..n:
        let row = a[0]
        total += row[0] + row[i]
    total

let n = read<Int>()
var rows = [List(1..=n)]
print(sum(rows, n))
