// expect: E0606
// A tuple of operators is an ordinary value outside an operation bound.
trait Tag:
    fn tag(self) -> Int
fn tagged<T: Tag>(x: T) -> Int = x.tag()
print(tagged((+, max))) // <- here
