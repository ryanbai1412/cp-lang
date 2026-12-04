// S31: other languages' literals: a struct built with `{ field: v }` and Rust's `[x; n]`, one
// diagnostic at each, read as the CP Lang they mean, so the values keep their facts (habit rows
// struct_literal_2, rust_repeat(_2)).
struct Point(x: Int, y: Int)
fn main(n: Int):
    let p = Point { x: n, y: 2 }
//                ^ E0103
//                     ^ resolves param n
    let a = [0; n]
//            ^ E0503
    print(p.x + a.len)
//        ^ resolves local p
//              ^ resolves local a

main(3)
