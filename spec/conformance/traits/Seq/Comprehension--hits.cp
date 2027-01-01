// expect: ok, output "9 3 9\n16 4 16"
// engines: next
use std.seq.{Comprehension}
fn pairs() -> yields (Int, Int):
    for i in 3..5: yield (i, i * i)
let squares = Comprehension(pairs())
for (x, h) in squares.hits(): print(x, h.key, h.val)
