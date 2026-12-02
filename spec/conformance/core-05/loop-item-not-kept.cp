// expect: E0602
// rule: 05.7.4 05.9.2
// A kept loop item borrows the list, so the list can't change while it is used.
var rows = [[1, 2, 3], [4]]
var best = [0]
for r in rows:
    if r.len > best.len: best = r
rows.push([5]) // <- here
print(best.len)
