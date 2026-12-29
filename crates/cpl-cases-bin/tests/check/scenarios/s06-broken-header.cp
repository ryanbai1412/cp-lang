// S6: `fn add(a: Int, b: List<`, one diagnostic; `a` and the body keep their facts. The edit cut
// off `-> Int` and `b`'s type, so `add`'s result and `a + b` are the parser's damage.
fn add(a: Int, b: List<
//    ^ E0101
    return a + b
//         ^ resolves param a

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
//          ^^^^^^^^^^^^^ <error>
    print(m)
//  ^^^^^^^^ ()
//        ^ resolves local m

main(3)
