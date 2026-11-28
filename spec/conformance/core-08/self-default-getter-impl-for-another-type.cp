// expect: E0606
// rule: 08.1.1
// A bodiless impl takes a `= self` default only where `Self` is the getter's type: `Str` is
// not `Int`, so `tag` is required (decision 714).
trait Tagged<T>:
    @get fn tag(self) -> T = self
impl Tagged<Int> for Str  // <- here
print(1)
