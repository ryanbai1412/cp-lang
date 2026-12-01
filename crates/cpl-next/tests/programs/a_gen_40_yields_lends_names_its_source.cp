// expect: ok, output "a\nb"
// rule: R05.9.2
// `yields lends(self) T` lends each item from the named source, here the walked struct
// (decision 763).
struct Bag:
    xs: List<Str>
    fn each(self) -> yields lends(self) Str:
        for x in self.xs:
            yield x
let b = Bag(xs: ["a", "b"])
for x in b.each():
    print(x)
