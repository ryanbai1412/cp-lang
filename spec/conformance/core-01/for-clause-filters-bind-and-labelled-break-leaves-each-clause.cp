// expect: ok, output "88 106 5"
// rule: R01.7.2
// A `for` clause's `if let` binds for the body; a `break` in the innermost clause leaves only it, so `else:` still runs; `break 'out` from a loop inside leaves every clause.
let m: List<?Int> = [None, Some(3), None, Some(5)]
var s = 0
for x in m if let c = x:
    s += c
for i in 0..4 if let c = m[i]:
    s += c * 10
var f = 0
for a in 0..3, b in 0..3:
    if a == 1: break
    f += 1
else:
    f += 100
var g = 0
'out: for a in 0..3, b in 0..3:
    for c in 0..3:
        if c == 2 and b == 1: break 'out
        g += 1
print(s, f, g)
