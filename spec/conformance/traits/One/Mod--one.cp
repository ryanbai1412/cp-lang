// expect: ok, output "1 0"
// engines: next
// `Mod<P>.one` is `1 % P`: zero under modulus 1.
fn o<T: One>() -> T = T.one
let a: Mod<7> = o()
let b: Mod<1> = o()
print(a, b)
