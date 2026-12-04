// S1: `xs.push(i *`, one diagnostic.
// owed: I2b (parser R5 readings); K4 (4.3 drop at parse damage)
fn add(a: Int, b: Int) -> Int:
    return a + b
//         ^ resolves param a
//         ^^^^^ Int

fn main(n: Int):
    var xs: List<Int> = []
//                      ^^ std.list.List<Int>
    for i in 0..n:
        xs.push(i *
//             ^ E0101
    var total = 0
    for x in xs:
        total += x
//      ^^^^^ Int
    let m = add(total, 1)
//          ^^^ resolves fn add
//          ^^^^^^^^^^^^^ Int
    print(m)
//  ^^^^^^^^ ()
//        ^ resolves local m

main(3)
