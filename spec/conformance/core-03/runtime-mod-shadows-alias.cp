// expect: ok, output "4 4 3\n3"
// rule: 03.5.1
// A local modulus shadows a module alias even in type arguments. A second
// module alias still means the type visible where it was declared.
type Z = Mod<11>
type Global = Z
fn residue(p: Int):
    type Z = Mod(p)
    let x: Z = Z(14)
    let y = "14".parse<Z>()!
    let z: Global = Mod<11>(14)
    print(x, y, z)
residue(5)
print(Z(14))
