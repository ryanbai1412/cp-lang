// expect: E0602
// rule: 05.9.2
// A kept row outlives its iteration but still borrows `rows` (decision 763).
var rows = [[1, 2], [3]]
let i = 0
var longest = List<Int>()
for row in rows:
    if row.len > longest.len: longest = row
rows.push([4]) // <- here
print(longest.len)
