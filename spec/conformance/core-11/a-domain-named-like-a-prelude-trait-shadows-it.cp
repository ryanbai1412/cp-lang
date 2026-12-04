// expect: ok, output "5"
// rule: 11.2.3
// A local name shadows a prelude name: a `domain Op` is the type of a parameter `i: Op`, not std`s `Op` trait.
domain Op = 0..3
let ops: [Op]Int = [Op] i => Int(i) + 5
fn level(i: Op) -> Int = ops[i]
print(level(Op(0)))
