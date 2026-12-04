let (n, m): (1..=9, 2..=100) = read()
domain V = 0..n
domain ‸1E = (u: V, v: V)
type ‸2Z = ‸3Mod(m)
fn f(e: ‸4E, x: ‸5Z) -> Z:
    x * x
let c = Comb<‸6Z>()
print(f((u: V(0), v: V(0)), Z(3)), c.choose(4, 2))
// A type the top level makes, `type Z = Mod(p)`'s or a product domain's, is named by its
// statement, at its binder and wherever a type writes it; the struct `type Z = Mod(m)` names is
// that struct (R03.5.1).
// expect 1: domain E = (u: V, v: V)
// expect 2: type Z = Mod(m)
// expect 3: pub struct Mod<const P: Int>(pub v: 0..P)
// expect 4: domain E = (u: V, v: V)
// expect 5: type Z = Mod(m)
// expect 6: type Z = Mod(m)
// expect-diags: none
