// expect: ok, output "5 6"
// rule: 11.2.3 04.2.28
// The program's own `domain Len` shadows std's `type Len`: as a type, a conversion and a walk.
let n = 3
domain Len = 1..=n
var a: [Len]Int = 0
a[Len(2)] = 5
var s = 0
for l in Len:
    s += Int(l)
print(a[Len(2)], s)
