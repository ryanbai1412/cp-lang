// expect: ok, output "2 YES 3"
// engines: next
use std.strings.{Needle}
fn elems<T, P: Needle<T>>(p: P) -> List<T> = p.needle()
print(elems("ab").len, yes(elems("ab") == ['a', 'b']), "banana".rsearch("an")!)
