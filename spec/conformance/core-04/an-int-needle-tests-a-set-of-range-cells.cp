// expect: ok, output "3"
// rule: 04.4.24
// An `Int` given where a range type is expected is a checked narrowing, `x in s` included.
var s: Set<1..=100> = Set()
s.insert(1)
s.insert(2)
var cur: Int = 1
while cur in s: cur += 1
print(cur)
