// expect: E0310
// has: "CP Lang names this argument `by`"
// Python's `sorted(key=f)` is `sorted(by: f)`: the label no fn takes gets the one it means (R06.1.6).
let xs = [3, 1, 2]
print(xs.sorted(key: x => -x))  // <- here
