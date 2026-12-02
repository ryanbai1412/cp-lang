// expect: R0301
// rule: 02.4.10
// Writing through `x!` on a `None` place traps; nothing is written (R02.4.10).
var m: List<?Int> = [Some(1), None]
m[1]! += 1 // <- here
print(m.len)
