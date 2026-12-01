// expect: E0602
// rule: 05.6.1
struct Parser(s: Str, var pos: Int)
fn parse(s: Str) -> lends Parser: Parser(s, 0)
var line = "abc"
let p = parse(line)
line.push('d') // <- here
print(p.pos)
