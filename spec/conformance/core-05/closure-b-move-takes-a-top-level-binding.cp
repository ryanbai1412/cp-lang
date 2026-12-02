// expect: ok, output "3 1"
// rule: 05.10.15
// A top-level `var` a `move` closure captures is its own copy, not the shared binding.
var xs = [1, 2, 3]
let f = move () => xs.len
xs = [4]
print(f(), xs.len)
