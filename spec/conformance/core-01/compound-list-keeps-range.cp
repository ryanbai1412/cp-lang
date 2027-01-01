// expect: ok, output "1 2 3\n2 1"
// rule: 01.6.4
let n = 5
var xs: List<0..n> = []
var rows: List<List<0..n>> = [[]]
xs += [1, 2, 3]
rows[0] += [2, 1]
print(xs)
print(rows[0])
