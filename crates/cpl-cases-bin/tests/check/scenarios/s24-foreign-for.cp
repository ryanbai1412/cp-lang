// S24: C, C++ and Java `for` headers and C's `while (n--)`: one diagnostic at each header,
// read as the `for` or `while` it means, so the loop variables are bound and every part keeps
// its facts (habit rows c_for, c_range_for, paren_for, for_of, c_countdown_report).
fn main(n: Int):
    let e = [(1, 2)]
    for (int i = 0; i < n; i++) print(i + n)
//      ^^^^^^^^^^^^^^^^^^^^^^^ E0503
//                      ^ resolves param n
//                                    ^ Int
    for (auto [u, v] : e) print(u + v)
//      ^^^^^^^^^^^^^^^^^ E0503
//                     ^ resolves local e
//                              ^ Int
    for (x in e): print(x.0)
//      ^^^^^^^^ E0503
//                      ^ resolves local x
    for y of e: print(y.1)
//        ^^ E0103
//                    ^ resolves local y
    var m = n
    while (m--)
//  ^^^^^^^^^^^ E0503
//         ^ resolves local m
        print(m)

main(3)
