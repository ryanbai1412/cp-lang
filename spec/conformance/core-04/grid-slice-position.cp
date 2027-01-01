// expect: ok, output "63 66\n63 66"
// rule: 04.2.18 04.4.11
// Both spellings of a mixed key use the domain value, even on offset axes.
domain R = 1..=3
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => 10 * Int(r) + Int(c)
print(g[2, ..].sum(), g[.., 2].sum())
print(g[(2, ..)].sum(), g[(.., 2)].sum())
