// expect: E0302
// rule: 08.1.2
// has: "`read`'s parameter `t` is not the type its trait's fn gives it"
struct Tag<S>(n: Int)

trait Reads:
    fn read(self, t: Tag<Self>) -> Int

struct Box2(n: Int)

impl Reads for Box2:
    fn read(self, t: Tag<Int>) -> Int = n + t.n  // <- here

print(Box2(1).read(Tag(3)))
