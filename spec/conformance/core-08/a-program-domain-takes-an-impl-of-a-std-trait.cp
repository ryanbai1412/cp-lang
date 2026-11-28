// expect: ok, output "2"
// rule: 08.5.2 02.9.1
// A program's `domain W` is declared there, as a struct is, so its impl of std's `Random` is
// no orphan, and `W` in the header names the domain, not a type parameter of the impl.
domain W = 0..3
impl Random for W:
    fn gen() -> W = W.nth(2)
print(gen<W>().ord)
