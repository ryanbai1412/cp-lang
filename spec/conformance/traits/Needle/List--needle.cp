// expect: ok, output "2 YES 1 3"
// engines: next
use std.strings.{Needle}
fn elems<T, P: Needle<T>>(p: P) -> List<T> = p.needle()
print(elems([3, 1]).len, yes(elems([3, 1]) == [3, 1]), [5, 3, 1, 3, 1].search([3, 1])!, [5, 3, 1, 3, 1].rsearch([3, 1])!)
