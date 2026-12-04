// expect: R0201 (checked)
// rule: 02.3.2
// `Str(len: ..)` holds a stored value as a range type does: `..` excludes its end, so a
// length-3 string outside `1..3` traps where it is stored.
let ok: Str(len: 1..3) = "ab"
print(ok)
let t: Str(len: 1..3) = "abc" // <- here
print(t)
