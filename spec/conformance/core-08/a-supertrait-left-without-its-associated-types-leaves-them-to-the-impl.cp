// expect: ok, output "2 9\n2\n0"
// rule: R08.1.1
// `trait Bidir<T>: Seq<T>` leaves `Seq`'s `Hit` to the impl, so a parameter bounded by `Bidir<T>`
// names `S.Hit` and has the impl's: an indexed sequence's search answers an entry, whether or not
// the bound also writes `Seq<T>`.
fn top<S: Bidir<T>, T: Ord>(s: S) -> lends(s) ?S.Hit = s.max()
fn both<S: Bidir<T> + Seq<T>, T: Ord>(s: S) -> lends(s) ?S.Hit = s.max()
let a = [5, 3, 9]
print(top(a)!.key, top(a)!.val)
print(both(a)!.key)
print(top(0..3)! - 2)
