// expect: ok, output "YES NO"
// engines: next
use std.geometry.{Pt, arg}
print(yes(arg(Pt(1, 0)) < arg(Pt(0, 1))), yes(arg(Pt(0, -1)) < arg(Pt(-1, 0))))
