// expect: ok, output "3"
// rule: 04.4.30
// The range argument in `S<0..10>` meets the header's domain bound.
// Its positions are the Ints in the range.
struct S<D: Domain>(base: Int):
    fn at(self, i: Int) -> D = D.nth(base + i)
let s = S<0..10>(1)
print(s.at(2))
