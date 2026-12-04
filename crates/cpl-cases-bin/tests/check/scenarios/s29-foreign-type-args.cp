// S29: other languages' type arguments: `List[Int]` and C++'s empty `<>`, one diagnostic at
// each, read as the CP Lang they mean, so the types and the call keep their facts (habit rows
// bracket_type_args, empty_type_args, empty_type_args_2).
fn size<T>(xs: List<T>) -> Int = xs.len
fn main(n: Int):
    let xs: List[Int] = [n, 2]
//              ^ E0105
//                       ^ resolves param n
    print(size<>(xs))
//            ^^ E0503
//        ^^^^ resolves fn size
//               ^^ resolves local xs
    let m: Map[Int, Int] = [:]
//            ^ E0105
    print(m.len + xs.len)
//        ^ resolves local m

main(3)
