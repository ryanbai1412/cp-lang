// expect: R0202 (checked)
// rule: 09.3.4
// A counter steps up to the largest Int with no overflow, as its loop ends there; arithmetic in
// the body still traps.
let top = 9223372036854775807
var c = 0
for i in top - 2..top:
    c += 1
print(c)
for i in top - 2..top:
    print(i + 2) // <- here
