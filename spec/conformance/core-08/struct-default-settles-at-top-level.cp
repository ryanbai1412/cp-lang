// expect: ok, output "2\n2"
// rule: 08.2.5
// A struct default fills a type parameter an omitted default also names before that default's
// `Int` does, at the top level as in a fn.
trait Tag:
    fn tag() -> Int
impl Tag for Int:
    fn tag() -> Int = 1
impl Tag for Bool:
    fn tag() -> Int = 2
struct S<F = Bool>(n: Int)
impl<F: Tag> S<F>:
    fn mk(n: Int, f: ?F = None) -> S<F> = S(n)
    fn which(self) -> Int = F.tag()
fn g() -> Int = S.mk(5).which()
print(S.mk(5).which())
print(g())
