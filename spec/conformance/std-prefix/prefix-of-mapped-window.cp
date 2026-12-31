// expect: ok, output "10 6 4"
// rule: 07.1.6
let xs = [8, 3, 2, 9]
let p = prefix(xs[1..3].map(x => 2 * x))
print(p.all, p.prefix(2), p.fold(2..3))
