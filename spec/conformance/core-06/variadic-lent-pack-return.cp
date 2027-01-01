// expect: E0603
// rule: 06.1.5
// A named pack follows the same ownership rule as a single lent argument.
fn pack<Ts>(..xs: Ts) -> Ts = xs // <- here
let p = pack(n: 3, s: "x")
print(p.n, p.s)
