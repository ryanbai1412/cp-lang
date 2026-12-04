// expect: ok, output "1 1"
// engines: next
// `mean()`: the average as `F64`, `None` when empty.
domain V = 0..2
domain Z = 0..0
fn bit(x: Bool) -> Int = if x: 1 else: 0
let a: [V]Int = [1, 2]
let z: [Z]Int = []
print(bit(a.mean() == Some(1.5)), bit(z.mean() == None))
