// expect: ok, output "3 0 0"
// rule: 03.2.1
// Layout is the type's, never the use's: where `Tree<D>` and `Tree<E>` lie in memory alike, so
// do their `?(P -> Int)` fields, and the empty `source` built in `Tree<E>.make` fits either.
domain D = 0..3
domain E = 0..0
struct Tree<P>(n: Int):
    pub var source: ?(P -> Int)
    fn make(n: Int) -> Tree<P> = Tree(n, None)
let a = Tree<D>.make(3)
let b = Tree<E>.make(0)
print(a.n, if let _ = a.source: 1 else: 0, b.n)
