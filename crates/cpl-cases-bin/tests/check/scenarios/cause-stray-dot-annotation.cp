// A stray `.` in an annotation leaves the variable `<error>`, explained by nothing the body says (check.md 4.1 `Cause::Parse`).
fn main():
    var latest: [.Int] = []
//               ^ E0103
//                ^^^ E0103
//                   ^ E0103
    print(latest.len())

main()
