// expect: E0606
// rule: 07.2.18
// has: "`Evens` does not implement `Sized`"
struct Evens(n: Int)
impl Seq<Int> for Evens:
    fn iter(self) -> yields Int:
        for i in 0..n:
            if i % 2 == 0: yield i
fn size<S: Sized>(xs: S) -> Int = xs.len
print(size(Evens(7))) // <- here
