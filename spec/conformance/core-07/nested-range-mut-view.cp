// expect: ok, output "1 4 3 2 5"
// rule: 07.4.17 12.4.6
var rows = [[1, 2, 3, 4, 5]]
let middle = 1..4
rows[0][middle].reverse()
print(rows[0])
