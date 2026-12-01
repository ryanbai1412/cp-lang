// expect: ok
// idiom: A10
var total = 0
for _ in 0..2:
    var seen = [false for _ in 0..3]
    seen[1] = true
    total += seen.count(b => b)
print(total)
