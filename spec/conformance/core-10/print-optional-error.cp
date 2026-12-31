// expect: E0606
// rule: 10.3.1
// has: "`x` may be None: it is a `?Int`, and `print` needs the `Int` inside"
let x: ?Int = 3
print(x) // <- here
