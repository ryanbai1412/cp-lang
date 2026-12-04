// S30: other languages' type spellings in signatures and annotations: a result type after
// `:` and an optional `Int?`, one diagnostic at each, read as the CP Lang they mean, so the
// fns and values keep their facts (habit rows colon_return_type, postfix_optional(_2)).
fn twice(x: Int): Int = 2 * x
//              ^ E0103
//                          ^ resolves param x
fn first(xs: List<Int?>) -> ?Int = xs[0]
//                   ^ E0105
//                                 ^^ resolves param xs
fn main(n: Int):
    let y: Int? = None
//            ^ E0105
    print(twice(y ?? n))
//        ^^^^^ resolves fn twice
//              ^ resolves local y
    print(first([y]) ?? 0)
//        ^^^^^ resolves fn first

main(3)
