// expect: E0606
// rule: 08.1.2 std.graph.Next
// The written impl for [V]S applies. Its S: Seq bound fails for Int.
domain V = 0..3
let a: [V]Int = [V] v => 0
print(a.out(V(1))) // <- here
