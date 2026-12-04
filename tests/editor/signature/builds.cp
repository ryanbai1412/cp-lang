// A call building a struct shows each way to build it: its `new`s beside its conversion,
// the active one the first that takes the argument a `(` says is coming (signature.md §1).
// `D.m(x)` converts `x` to a member of `D`, so it shows that member's struct. A call of a
// type converts to it: an alias shows itself, then the struct it names, if any.
domain Town = 0..5
type Z = Mod<7>
fn f() -> Int:
    let a = Str(‸1)
    let b = Town.cuts(‸2)
    let c = Z(‸3 1)
    let d = Town(‸4 2)
    let e = Int(‸5 Town(3))
    0
// expect 1: pub struct Str @ no parameter, pub fn new() -> Str @ no parameter
// expect 2: pub struct Cut<D: Domain> @ no parameter
// expect 3: type Z = Mod<7> @ no parameter, pub struct Mod<const P: Int>(pub v: 0..P) @ pub v: 0..P, pub fn new(x: Int) -> Mod<P> @ x: Int
// expect 4: domain Town = 0..5 @ no parameter
// expect 5: type Int @ no parameter
// expect-diags: E0303@435..446
