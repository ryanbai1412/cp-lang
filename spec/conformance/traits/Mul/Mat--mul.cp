// expect: ok, output "7 10 15 22"
// engines: next
use std.matrix.{Mat}
let a = Mat<Int>.from_rows([[1, 2], [3, 4]])
let s = a * a
print(s.get(0, 0), s.get(0, 1), s.get(1, 0), s.get(1, 1))
