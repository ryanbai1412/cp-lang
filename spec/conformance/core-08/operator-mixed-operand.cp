// expect: ok, output "7 -7"
// rule: 08.1.5
struct Offset: x: Int
fn (a: Offset) + (b: Int) -> Offset = Offset(a.x + b)
fn -(a: Offset) -> Offset = Offset(-a.x)
var a = Offset(2)
a += 5
print(a.x, (-a).x)
