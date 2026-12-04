// S23: C's `c ? a : b` and Python's `a if c else b`: one diagnostic at the `?` or the `if`,
// read as the inline `if` they mean, so every part keeps its facts and the value its type
// (habit rows c_ternary, python_ternary).
fn main(n: Int):
    let x = n > 1 ? n : 0
//                ^ E0503
//          ^ resolves param n
//                  ^ resolves param n
    let y = n if n > 1 else 0
//            ^^ E0503
//          ^ resolves param n
//               ^ resolves param n
    print(x + y)
//        ^ Int
//            ^ Int

main(3)
