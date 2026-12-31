// expect: R0001
// rule: 07.1.6
let r = 1..6 by 2
let p = r.scan(+) // <- here
print(p.all)
