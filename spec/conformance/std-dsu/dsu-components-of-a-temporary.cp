// expect: ok, output "4 3"
// rule: 05.11
// A getter on a `Dsu` lends its receiver (the `@cache` parent list), so a temporary passed to
// it at its last read is lent, never moved.
var d = Dsu<0..4>()
d.unite(0, 1)
print(Dsu<0..4>().components, d.components)
