// expect: ok, output "1\n2\n1 0"
// rule: R06.4.12
// An entry has no walk or index of its own, so `for` and `[]` read it as its value.
let g = [[1, 2], [3]]
let e = g.max(by: l => l.len)!
for x in e: print(x)
print(e[0], e.key)
