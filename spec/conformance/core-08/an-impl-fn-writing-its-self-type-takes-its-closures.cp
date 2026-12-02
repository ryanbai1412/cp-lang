// expect: ok, output "5 5"
// rule: 08.1.2
// An impl's fn that writes its struct's type where the trait says `Self` holds the same
// closures as `self`, through a generic call too (decision 785).
struct Tag<S>(n: Int)

trait Reads:
    fn read(self, t: Tag<Self>) -> Int

struct Box2:
    f: Int -> Int

impl Reads for Box2:
    fn read(self, t: Tag<Box2>) -> Int = f(t.n)

fn go<S: Reads>(s: S, t: Tag<S>) -> Int = s.read(t)

let b = Box2(k => k + 2)
print(go(b, Tag(3)), b.read(Tag(3)))
