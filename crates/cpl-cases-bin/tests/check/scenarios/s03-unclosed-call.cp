// S3: `let m = add(total,`, one diagnostic, and `m` keeps the declared result `Int`.
// owed: K4 (4.3 declared result)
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
    let m = add(total,
//             ^ E0101
    print(m)
//  ^^^^^^^^ ()
//        ^ Int

main(3)
