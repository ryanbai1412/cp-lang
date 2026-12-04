// expect: ok, output "12 5 12"
// engines: next
// Read by cut, the sum left of it; by position, the sum through it.
domain D = 0..3
var f = Prefix<D, Int>.filling()
f.set(0, 5)
f.set(1, 7)
print(f[D(1).r], f[D(0)], f[D(1)])
