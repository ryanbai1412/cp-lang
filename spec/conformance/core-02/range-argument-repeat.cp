// expect: ok, output "4 5"
// rule: 04.3.4
// input: "5\n"
let n: Int = read()
var a = Dsu<0..n>()
a.unite(0, n - 1)
print(a.components, Dsu<0..n>.new().components)
