// expect: ok, output "7"
// engines: next
use std.mod.{Residue}
type Z = Mod<7>
print(Z.modulus())
