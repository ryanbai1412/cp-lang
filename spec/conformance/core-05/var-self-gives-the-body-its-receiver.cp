// expect: ok, output "3 12"
// rule: 05.7.2
// `var self` owns its receiver like any `var` parameter, so a `move` closure may take it.
fn wrap(var self: (Int, Int) -> Int) -> ((Int, Int) -> Int) = move (a, b) => self(a, b)
let add = (a: Int, b: Int) => a + b
let mul = (a: Int, b: Int) => a * b
print(add.wrap()(1, 2), mul.wrap()(3, 4))
