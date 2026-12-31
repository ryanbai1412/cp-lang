// expect: R0101
// rule: 07.1.6
let a = [9, 2, 3, 9]
let p = a[1..3].scan(+)
print(p.through(0)) // <- here
