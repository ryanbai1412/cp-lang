// expect: ok, output "0 3"
// engines: next
fn z<T: Zero>() -> T = T.zero
let m: Mod<7> = z()
print(m, m + Mod<7>(3))
