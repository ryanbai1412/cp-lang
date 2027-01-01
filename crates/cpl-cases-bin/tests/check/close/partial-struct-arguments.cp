// A static call infers the struct argument left after the explicit prefix (R08.2.5).
struct Pair<A, B>:
    a: A
    b: B
    fn make(a: A, b: B) -> Pair<A, B> = Pair<A, B>(a, b)
let pair = Pair<Int>.make(1, true)
let second = pair.b
//           ^^^^^^ Bool
