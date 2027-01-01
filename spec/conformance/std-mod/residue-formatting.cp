// expect: ok, output "6 [0006]\n0,6"
// rule: std.mod.Mod.new
// The same reduced digits reach a string, padded interpolation, and a sequence.
let residue = Mod<7>(-1)
print(residue.show(), "[{residue:04}]")
print([Mod<7>(0), residue], sep: ",")
