// bc65b7cf7: a cell read is looked up while the type it reads is unsettled: `d`'s arc `to`
// waits on `U`, and reading that variable as the error skipped the read. A list that holds
// the error still reads it: `[nope][0]` is the error, and `x.abs` says nothing more.
use std.graph.{Next}
domain V = 0..3
struct Chain:
    w: Int
impl<U: Domain> Next<U> for Chain:
    type Arc = (to: U, w: Int)
    fn out(self, u: U) -> yields (to: U, w: Int):
        if Int(u) + 1 < U.count: yield (to: U(Int(u) + 1), w: self.w)
fn far(c: Chain) -> Int:
    let d = dijkstra(c, from: [(V(0), 0)])
    let x = d[V(2)]
//          ^^^^^^^ std.optional.Optional<Int>
    x!
fn first_plus_one() -> Int:
    let x = [nope][0]
//           ^^^^ E0201
//          ^^^^^^^^^ <error>
    x.abs + 1
fn main():
    print(far(Chain(4)))
    print(first_plus_one())
main()
