// S25: other languages' lambdas, print macro, f-string and keyword argument: one diagnostic
// at each foreign sign, read as the CP Lang it means, so every part keeps its facts (habit rows
// arrow_lambda, rust_closure, rust_print, f_string_prefix, keyword_arg).
fn main(n: Int):
    let xs = [n, 2]
    let a = xs.map(x -> x + n).collect()
//                   ^^ E0103
//                      ^ resolves local x
//                          ^ resolves param n
    let b = xs.map(|y| y * 2).collect()
//                 ^^^ E0103
//                     ^ resolves local y
    println!("{} {}", a, b)
//  ^^^^^^^^^^^^^^^^^^^^^^^ E0103
//                    ^ resolves local a
    print(f"n = {n}")
//        ^ E0103
//               ^ resolves param n
    print(xs, sep=", ")
//               ^ E0103
//        ^^ resolves local xs

main(3)
