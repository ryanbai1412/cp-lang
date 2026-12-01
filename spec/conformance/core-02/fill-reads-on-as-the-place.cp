// expect: ok, output "5 5\n5"
// rule: 02.4.1
// `(place ??= init)` fills an empty optional place with `init` and reads on as the place: a filled one keeps its value.
var m: ?Int = None
let v = (m ??= 5)
print(v, m!)
let w = (m ??= 7)
print(w)
