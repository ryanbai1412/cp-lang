// expect: ok, output "-5 1 2 1\n-12\n-5 -4 -3"
// rule: 01.8.4
// `-5..` holds more positions than an `Int` counts, and still walks, reads and slices.
let s = -5..
print(s.first!, if s.contains(-5): 1 else: 0, s.nth(7), if s.contains(Int.MAX - 1): 1 else: 0)
var t = 0
for i in s:
    if i > 2: break
    t += i
print(t)
print(List(s.take(3)))
