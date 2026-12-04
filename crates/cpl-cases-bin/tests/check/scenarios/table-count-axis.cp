// A table over a range ending at a count reads each name of its axis once: the axis type and
// the walk over its written ends name the same tokens (resolution.md R1).
fn halves<V: Domain>(xs: [V]Int):
    let t = [0..V.count - 1] i => xs.len - i
//              ^ resolves type param V
//                ^^^^^ resolves method Domain.count
    print(t.len)

fn main(n: Int):
    domain W = 0..n
    let xs: [W]Int = 1
    halves(xs)

main(3)
