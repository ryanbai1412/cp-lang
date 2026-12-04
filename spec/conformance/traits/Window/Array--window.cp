// expect: ok, output "2 20 30"
// engines: next
domain V = 0..4
let a: [V]Int = [10, 20, 30, 40]
let w = a.window(1, 3)
print(w.len, w[V(1)], w[V(2)])
