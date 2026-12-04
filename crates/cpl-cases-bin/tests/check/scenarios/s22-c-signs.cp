// S22: C's cast, `&`, `*` and `auto` as a C++ contestant writes them: one diagnostic at each
// foreign sign, and the CP Lang under it keeps its facts (habit rows c_cast, c_address,
// c_deref, c_auto).
fn main(n: Int):
    let y = (long long)n * n
//          ^^^^^^^^^^^ E0503
//                     ^ resolves param n
    let p = &y
//          ^ E0503
//           ^ resolves local y
    print(*p)
//        ^ E0503
//         ^ resolves local p
    auto z = y + 1
//  ^^^^ E0503
//           ^ resolves local y
    print(z)
//        ^ resolves local z

main(3)
