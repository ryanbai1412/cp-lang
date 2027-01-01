// expect: ok, output "123 9 0"
// rule: 01.8.5
domain R = 0..2
domain K = 0..2
var seen = 0
fn row(i: Int) -> R:
    seen = seen * 10 + i
    R(i - 1)
fn key() -> K:
    seen = seen * 10 + 3
    K(1)
var cells: [R, R][K]Int = [K] _ => 0
cells[row(1), row(2), key()] += 9
print(seen, cells[R(0), R(1), K(1)], cells[R(1), R(0), K(1)])
