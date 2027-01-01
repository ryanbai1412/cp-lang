// expect: ok, output "3 1 5 2 0 4"
// input: "32\n"
// Index each payload by its original position to check stability at both extremes.
let n = read<Int>()
let keys = [Int.MAX, -1, 0, Int.MIN, Int.MAX, -1]
var rows = [(keys[i], List.filled(n, i)) for i in 0..keys.len]
rows.radix_sort(by: .0)
print([row.1[n - 1] for row in rows])
