// expect: ok, output "3"
// rule: 01.6.4
// An `if` without `else` is a statement, so the `if`/`else` closing its body is one too: its `+=` and `max=` arms need no common type.
var far = 0
let o: ?Int = Some(3)
if let d = o:
    if d > 3:
        far += 1
    else:
        far max= d
print(far)
