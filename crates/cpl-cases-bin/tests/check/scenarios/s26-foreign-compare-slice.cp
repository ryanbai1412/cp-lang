// S26: other languages' comparison and slice signs: one diagnostic at each, read as the
// CP Lang it means, so every part keeps its facts (habit rows cmp_token, cmp_token_3,
// index_item, reversed_slice).
fn main(n: Int):
    let xs = [n, 2, 3]
    let m = xs.first
    print(yes(n !in xs))
//              ^ E0107
//                  ^^ resolves local xs
    print(yes(m is not None))
//                 ^^^ E0107
//            ^ resolves local m
    print(xs[1:n])
//            ^ E0103
//             ^ resolves param n
    print(xs[::-1])
//           ^^ E0103
//        ^^ resolves local xs

main(3)
