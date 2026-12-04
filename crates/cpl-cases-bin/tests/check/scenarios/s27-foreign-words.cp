// S27: other languages' statement and header words: `;`, `&&`, `then`, `step` and `new`, one
// diagnostic at each, read as the CP Lang it means, so every part keeps its facts (habit rows
// statement_end_help, replace_with, foreign_then, foreign_step, foreign_new).
struct P:
    x: Int

fn main(n: Int):
    let a = n + 1;
//               ^ E0107
//          ^ resolves param n
    if a > 0 && n < 3 then
//           ^^ E0107
//                    ^^^^ E0103
//              ^ resolves param n
        print(a)
//            ^ resolves local a
    for i in 0..n step 2:
//                ^^^^ E0103
//              ^ resolves param n
        print(i)
//            ^ resolves local i
    let p = new P(x: n)
//          ^^^ E0503
//              ^ resolves type P
    print(p.x)
//        ^ resolves local p

main(3)
