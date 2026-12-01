// expect: ok, output "b"
// rule: 05.6.1
// A `lends` result makes the whole struct borrowed; its `var` fields stay writable.
struct Parser(s: Str, var pos: Int)
impl Parser:
    fn peek(self) -> Char = self.s[self.pos]
    fn bump(mut self):
        self.pos += 1
fn parse(s: Str) -> lends Parser: Parser(s, 0)
var line = "abc"
var p = parse(line)
p.bump()
print(p.peek())
