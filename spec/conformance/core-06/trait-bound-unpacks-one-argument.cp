// expect: ok, output "23 45"
// rule: 06.1.4 08.1.4
trait Apply<T>:
    fn apply(self, x: T) -> Int
impl<T> Apply<T> for T -> Int:
    fn apply(self, x: T) -> Int = self(x)
fn use_it<T, F: Apply<T>>(x: T, f: F) -> Int = f.apply(x)
print(use_it((2, 3), (a, b) => 10 * a + b), use_it((x: 4, y: 5), (a, b) => 10 * a + b))
