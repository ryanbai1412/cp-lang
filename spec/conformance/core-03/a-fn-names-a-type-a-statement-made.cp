// expect: ok, output "3\n4"
// rule: 03.5.1 11.1.1
// input: "7\n"
// A fn's signature and body name `Z`, the type `type Z = Mod(p)` makes from a value read at
// run time, though the fn is checked before that statement runs.
fn twice(x: Z) -> Z = x + x

let p: 2..=100 = read()
type Z = Mod(p)

fn lift(x: Int) -> Z = Z(x)

print(twice(lift(5)))
print(twice(twice(Z(1))))
