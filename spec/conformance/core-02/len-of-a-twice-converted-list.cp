// expect: ok, output "2"
// The engine panicked (index out of bounds in exec.rs) on the length of `List(List(xs))` whose
// items are sums (fuzz seed 76, reduced).
let l2 = [(-4 + -2), 6]
let l3 = List(l2)
let l4 = List(l3)
print(l4.len)
