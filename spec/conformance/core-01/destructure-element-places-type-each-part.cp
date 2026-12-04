// expect: ok, output "-1 true 7"
// rule: 01.6.4
// Each part of `(a[i], b[j]) = (..)` takes its type from its place, as `a[i] = None` would.
var a: [0..3]?Int = None
var b: [0..3]Bool = false
a[1] = Some(2)
(a[1], b[2]) = (None, true)
print(a[1] ?? -1, if b[2]: "true" else: "false", (a[0] ?? 7))
