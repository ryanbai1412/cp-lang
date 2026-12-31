// expect: ok, output "2 20 30 3 4"
// rule: 07.4.17
domain V = 0..4
let a: [V]Int = [10, 20, 30, 40]
let w: Slice<[V]Int> = a.window(1, 3)
print(w.len, w[V(1)], w[V(2)], w.end, a.end)
