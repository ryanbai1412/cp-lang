// expect: ok, output "7 3 8"
// rule: 02.6.4
// `Self` in a struct method's signature, and in an inherent impl's, is the struct at its own
// parameters: `List<Self>` in `P<T>` is `List<P<T>>`.
struct P<T>(x: T):
    fn twice(self) -> lends List<Self> = [self, self]
    fn with(self, var x: T) -> Self = P(x)
impl<T> P<T>:
    fn three(self) -> lends List<Self> = [self, self, self]
print(P(7).twice()[1].x, P(7).three().len, P(7).with(8).x)
