// expect: E0303
// rule: 08.2.5
// `Int` takes no type arguments; the argument is not silently dropped.
let k: Int<3> = 1 // <- here
print(k)
