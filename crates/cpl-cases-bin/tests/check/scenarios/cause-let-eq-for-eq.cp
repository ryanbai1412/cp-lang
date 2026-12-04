// `==` for `=` in a `let` leaves the bound names `<error>`, explained by nothing the body says (check.md 4.1 `Cause::Parse`).
// owed: K3b
fn main():
    let (n, m) == (1, 2)
//             ^^ E0103
    print(n + m)

main()
