// expect: E0606
// rule: R04.2.21
// `ahead` steps through a domain's positions: a struct that is no domain has none.
struct P(x: Int)
let p = P(1)
let q = p.ahead(1)  // <- here
