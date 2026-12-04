// close, remembered failure: a variable a failed argument reached remembers it, and `close`
// makes it that error without a second diagnostic (no E0806 for `T`).
fn main():
    let s = sum(missing)
//              ^^^^^^^ E0201
//          ^^^^^^^^^^^^ <error>
    print(s)
main()
