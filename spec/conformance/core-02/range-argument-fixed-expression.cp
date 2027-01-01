// expect: ok, output "6"
// rule: 04.3.4
// input: "3\n"
fn components(n: Int) -> Int:
    let size = n
    var d: Dsu<0..=2 * size> = Dsu<0..=2 * size>()
    d.unite(0, 2 * size)
    d.components
print(components(read()))
