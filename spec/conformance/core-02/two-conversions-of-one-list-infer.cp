// expect: ok, output "YES"
// Two `List(xs)` of one list each know their element type (fuzz seed 62, reduced: E0606 said
// the lambda's parameter `_` has no `impl Ord`).
var v1 = -6
let l2 = [(v1 * v1), (2 * v1)]
let l4 = List(l2)
let v5 = v1
let l7 = List(l2)
print(yes((((6 < -6) and (v5 <= -6)) or l7.any(p8 => (p8 >= p8)))))
