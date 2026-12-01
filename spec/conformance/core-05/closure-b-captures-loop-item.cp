// expect: ok, output "9"
// rule: 05.10.1
let xs = [[1, 2], [3]]
var total = 0
for row in xs:
    total += row.sum(of: x => x * row.len)
print(total)
