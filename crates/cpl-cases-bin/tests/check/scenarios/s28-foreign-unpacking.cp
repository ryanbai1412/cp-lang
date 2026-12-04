// S28: other languages' unpacking and arms: `for a, b in`, `a, b = b, a`, `case 1:` and
// `let [a, b] =`, one diagnostic at each, read as the CP Lang it means, so every part keeps its
// facts (habit rows bare_tuple_pattern_2, tuple_assign_2, c_case, list_pattern).
fn main(n: Int):
    let xs = [(n, 2)]
    for a, b in xs:
//      ^^^^ E0103
//              ^^ resolves local xs
        print(a + b)
//            ^ resolves local a
//                ^ resolves local b
    var x = 1
    var y = n
    x, y = y, x
//  ^^^^ E0103
//         ^ resolves local y
    match x:
        case 1:
//      ^^^^ E0503
            print(y)
//                ^ resolves local y
        _ =>
            print(0)
    let [p, q] = [n, n]
//      ^ E0106
//                ^ resolves param n
    print(p + q)
//        ^ resolves local p

main(3)
