// S4: the declaration `total` renamed `tota`, one diagnostic for all uses, each use unresolved.
// owed: K7 (6.3 one diagnostic per unresolved spelling)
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
    var tota = 0
    for x in xs:
        total += x
//      ^^^^^ E0201
//      ^^^^^ resolves nothing
    let m = add(total, 1)
//          ^^^ resolves fn add
//              ^^^^^ resolves nothing
    print(m)
//  ^^^^^^^^ ()
//        ^ resolves local m

main(3)
