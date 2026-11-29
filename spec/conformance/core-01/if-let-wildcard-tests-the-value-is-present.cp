// expect: ok, output "0 1\nskipped\n1"
// rule: 01.7.1
// `_` in an `if let` binder is a pattern against the optional's value, so `None` fails it
// like any other: the header tests presence and binds nothing.
let none: ?Int = None
let some: ?Int = Some(3)
print(if let _ = none: 1 else: 0, if let _ = some: 1 else: 0)
if let _ = none: print("ran")
else: print("skipped")
var n = 0
var xs: List<?Int> = [Some(1), None, Some(2)]
while let _ = xs.pop()!: n += 1
print(n)
