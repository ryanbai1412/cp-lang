// expect: E0606
// rule: R08.1.1
// has: "`impl Positional` needs an `impl Sized` for the same type"
// `impl<D: Domain> Sized for D` is for every domain, not every type: `Two` is no domain, so its
// `impl Positional` has no `Sized` beside it, and a generic `s.len` would find no `len`.
struct Two:
    a: Int
    @get pub fn len(self) -> Int = 2
impl Seq<Int> for Two:
    fn iter(self) -> yields lends Int:
        yield self.a
        yield self.a + 1
impl Positional<Int> for Two: // <- here
    fn nth(self, k: Int) -> lends Int = self.a + k
fn f<S: Positional<Int>>(s: S) -> Int = s.len
print(f(Two(a: 3)))
