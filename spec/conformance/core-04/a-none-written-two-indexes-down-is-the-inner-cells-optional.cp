// expect: ok, output "2 1 7"
// rule: R01.6.4
// `ll[0][1] = None` writes a cell two indexes down: the value is typed as that cell, as one index's is.
var ll: List<List<?Int>> = [[Some(1), Some(2)], [None]]
ll[0][1] = None
ll[1][0] = Some(7)
var n = 0
for x in ll[0] if let c = x:
    n += c
print(ll[0].len, n, ll[1][0] ?? 0)
