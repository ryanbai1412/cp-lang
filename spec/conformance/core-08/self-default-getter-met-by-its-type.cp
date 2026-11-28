// expect: ok, output "3 4"
// rule: 08.1.1
// A `= self` getter default is a bodiless impl's whose `Self` is the getter's type, as std's
// `impl Target<Int> for Int` is; a record with the field meets the trait by it (decision 714).
trait Tagged<T>:
    @get fn tag(self) -> T = self
impl Tagged<Int> for Int
fn tag_of<A: Tagged<Int>>(a: A) -> Int = a.tag
print(tag_of(3), tag_of((tag: 4)))
