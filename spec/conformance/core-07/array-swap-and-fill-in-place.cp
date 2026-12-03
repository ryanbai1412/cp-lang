// expect: ok, output "4 1 3 1\n7 7 7 7\n3 2 1\nz z z z"
// rule: 07.3.6
// `[D]T` is `IndexedMut`, so `a.swap(i, j)` trades two keys in place, and `s.fill(x)` (R07.11.1)
// writes every element of a `var` array.
domain V = 0..4
var a: [V]Int = [3, 1, 4, 1]
a.swap(V(0), V(2))
print(a)
a.fill(7)
print(a)
var b: [0..3]Int = [1, 2, 3]
b.swap(0, 2)
print(b)
var e: [V]Str = ["a", "b", "c", "d"]
e.fill("z")
e.swap(V(1), V(1))
print(e)
