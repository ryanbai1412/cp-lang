// expect: E0602
// rule: 05.7.4 05.9.2
var rows = [[1, 2], [3]]
var best = List<Int>()
for r in rows:
    if r.len > best.len: best = r      // fine: best is now lent from rows
rows.push([4])                         // error: rows is lent to best until its last use // <- here
print(best)
