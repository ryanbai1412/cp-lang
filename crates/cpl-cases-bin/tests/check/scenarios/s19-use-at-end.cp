// S19: `use std.` at the end of the file, one diagnostic.
// owed: I2b (no panic since fef0538ad; three diagnostics, E0107 at `.`, E0206 `no module std` and E0501 at 1:1, where one is owed)
fn add(a: Int, b: Int) -> Int:
    return a + b
//         ^ resolves param a
//         ^^^^^ Int

fn main(n: Int):
    var xs: List<Int> = []
//                      ^^ std.list.List<Int>
    for i in 0..n:
        xs.push(i * 2)
//      ^^ resolves local xs
//         ^^^^ resolves method impl ListLiteral<T> for List<T>.push
//              ^^^^^ Int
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
use std.
//     ^ E0108
