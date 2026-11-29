// expect: E0606
// Entries under a non-default `over:` are `?W` (None is no path): plain `Int` entries name the `Lifted` bound they lack.
domain V = 0..3
let d: [V, V]Int = [V, V] (i, j) => Int(i) + Int(j)
let m = Mat(d, over: Semiring(min, +))  // <- here
print(m.get(0, 1))
