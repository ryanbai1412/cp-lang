// expect: ok, output "4"
// rule: 05.4.5
trait Bump:
    fn bump(self, x: ?mut Int = None)
struct Counter(n: Int)
impl Bump for Counter:
    fn bump(self, x: ?mut Int = None):
        if let a = x:
            a += self.n
fn apply<T: Bump>(v: T, mut x: Int):
    v.bump(mut x)
var y = 1
apply(Counter(3), mut y)
print(y)
