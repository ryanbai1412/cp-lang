// expect: ok, output "128 8128"
// rule: 04.2.27
// A primitive domain uses its library count and ordinal conversion.
var total = 0
for c in Char:
    total += Int(c)
print(Char.count, total)
