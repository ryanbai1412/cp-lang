// expect: ok, output "before\nx after"
// rule: 05.3.2
// Only the second packed loan crosses a call that can replace its owner.
// copies: 1
enum Q = Ask(s: Str) | Skip
var q = Q.Ask("before")
fn clear():
    q = Q.Skip
struct Reset()
impl Show for Reset:
    fn write_to(self, mut out: Str, sep: ?Str):
        clear()
        out.push('x')
match q:
    Ask(s) => print(s)
    Skip => print("none")
q = Q.Ask("after")
match q:
    Ask(s) => print(Reset(), s)
    Skip => print("none")
