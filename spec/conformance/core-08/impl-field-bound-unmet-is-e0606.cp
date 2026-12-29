// expect: E0606
// rule: 08.2.13
// An impl's field bound is checked at each field: a fn field is no `Show`.
trait Describe:
    fn describe(self) -> Str
struct W<S>(s: S)
impl<S> Describe for W<S> where fields(S): Show:
    fn describe(self) -> Str = "w"
print(W((1, (x: Int) => x)).describe())  // <- here
