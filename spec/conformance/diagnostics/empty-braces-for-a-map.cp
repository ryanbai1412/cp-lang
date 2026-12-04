// expect: E0302
// has: "an empty Map<Int, Int> is `Map()`"
// Python's `{}` is no CP Lang literal: a struct its constructor makes with no arguments is `T()`.
var m: Map<Int, Int> = {}  // <- here
m[1] = 2
print(m)
