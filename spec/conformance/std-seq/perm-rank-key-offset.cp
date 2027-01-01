// expect: ok, output "2 -1 2"
// A named domain can start away from zero. Factorial weights use ordinals.
domain P = 5..8
let p: [P]P = [P(6), P(5), P(7)]
print(p.perm_rank(), p.perm_sign(), p.perm_order())
