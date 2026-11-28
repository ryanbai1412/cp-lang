// expect: E0606
// rule: 08.1.1
// A `= self` getter default makes no type meet its trait without an impl: `Int` has none of
// `Tagged` (decision 714).
trait Tagged<T>:
    @get fn tag(self) -> T = self
fn tag_of<A: Tagged<Int>>(a: A) -> Int = a.tag
print(tag_of(3))  // <- here
