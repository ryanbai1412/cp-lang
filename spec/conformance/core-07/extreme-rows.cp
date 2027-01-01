// expect: ok, output "0 0 4 4"
// input: "5\n"
// rule: R07.9.8
let n = read<Int>()
var rows = [[i for i in 0..n]]
for i in 1..n: rows.push([i])
let small = rows.min(by: x => -x.len)!
let large = rows.max(by: x => x.len)!
print(small.key, large.key, small.val[n - 1], large.val[n - 1])
