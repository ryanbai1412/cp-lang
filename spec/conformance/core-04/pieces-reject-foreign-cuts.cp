// expect: E0606
// rule: 04.2.28
domain Rail = 0..10
domain Road = 0..10
let (domain P, piece) = Rail.pieces(cuts: [Road.cuts.nth(3)]) // <- here
