// expect: E0303
// has: "`Int(x)` converts one value, found 0"
// A core type has no constructor: `Int(x)` converts its one value, and `Int()` names none.
print(Int(3))
print(Int())  // <- here
