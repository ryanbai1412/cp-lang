// expect: ok, output "same differ"
// engines: next
use std.show.{Pack}
let a = Pack(1, Pack("a", ()))
print(if a.hash() == Pack(1, Pack("a", ())).hash(): "same" else: "differ", if a.hash() == Pack(1, Pack("b", ())).hash(): "same" else: "differ")
