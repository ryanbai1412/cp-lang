// expect: ok, output "3 9\n4 16"
// engines: next
use std.seq.{Comprehension}
fn pairs() -> yields (Int, Int):
    for i in 3..5: yield (i, i * i)
let squares = Comprehension(pairs())
for (k, x) in squares.items: print(k, x)
