// expect: E0603
// rule: 05.6.1
struct Parser(s: Str, var pos: Int)
fn parse(s: Str) -> lends Parser: Parser(s, 0)
fn keep() -> Parser:
    let line = "abc"
    parse(line) // <- here
print(keep().pos)
