// S21: `let x = Int(` as typed, one diagnostic, and `Int` still names the core type, so hover
// and signature help find it.
fn main(n: Int):
    let y = n + 1
//          ^ resolves param n
    let x = Int(
//          ^^^ resolves type Int
//             ^ E0101

main(3)
