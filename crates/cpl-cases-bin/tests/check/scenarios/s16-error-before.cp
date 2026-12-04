// S16: `xs.push(foo(1))` before `xs.push(3)`, `xs` unannotated: `xs: List<Int>`, one diagnostic.
fn add(a: Int, b: Int) -> Int:
    return a + b
//         ^ resolves param a
//         ^^^^^ Int

fn main(n: Int):
    var xs = []
//           ^^ std.list.List<Int>
    for i in 0..n:
        xs.push(i * 2)
//      ^^ resolves local xs
//         ^^^^ resolves method impl ListLiteral<T> for List<T>.push
//              ^^^^^ Int
    xs.push(foo(1))
//          ^^^ E0201
    xs.push(3)
//  ^^ std.list.List<Int>
    var total = 0
    for x in xs:
//           ^^ std.list.List<Int>
        total += x
//      ^^^^^ Int
    let m = add(total, 1)
//          ^^^ resolves fn add
//          ^^^^^^^^^^^^^ Int
    print(m)
//  ^^^^^^^^ ()
//        ^ resolves local m

main(3)
