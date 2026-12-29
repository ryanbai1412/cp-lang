// expect: ok, output "1 | 7 |"
// rule: 08.2.13
// engines: next
// An impl's `where fields(S): Show` is met field by field where the impl is taken.
trait Describe:
    fn describe(self) -> Str
struct W<S>(s: S)
impl<S> Describe for W<S> where fields(S): Show:
    fn describe(self) -> Str:
        var out = ""
        for f in fields(self.s):
            out += "{f} | "
        out
print(W((1, 7)).describe().trim())
