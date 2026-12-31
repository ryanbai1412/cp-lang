// expect: E0806
// has: "cannot infer the type argument `M` for `Comb`"
// has: "`Comb<M>`"
// lacks: "new"
let c = Comb() // <- here
