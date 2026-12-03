// expect: ok, output "3 4 5"
// rule: 11.2.3 02.7.1
// A variant of the program's own enum is a local name: it shadows the prelude's struct of
// that name, as a call and as a pattern.
enum Op = List(a: Int, b: Int) | Dsu(a: Int) | HashSet
fn value(o: Op) -> Int = match o:
    List(a, b) => a + b
    Dsu(a) => a
    HashSet => 5
print(value(List(1, 2)), value(Dsu(4)), value(HashSet))
