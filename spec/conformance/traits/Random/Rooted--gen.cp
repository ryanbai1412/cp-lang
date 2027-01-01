// expect: ok, output "5 YES"
// engines: next
domain V = 0..5
domain Pre = 0..5
let t = gen<Rooted<V, Pre, V>>(shape: Star)
print(V.count, yes(V.all(v => t.depth(v) <= 1)))
