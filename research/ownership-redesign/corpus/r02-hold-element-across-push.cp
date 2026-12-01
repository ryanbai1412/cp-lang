// expect: error E0602
// idiom: R2
var rows = [[1], [2]]
let r = rows[0]
rows.push([3])
print(r)
