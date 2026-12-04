// The base program of check.md 0.3, intact.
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
