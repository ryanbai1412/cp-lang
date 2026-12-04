// expect: ok, output "100 300 6"
// rule: 03.1.7
// `^`, `+` and `gcd` over range elements fold in `Int`, each element read as an `Int`.
let a: List<0..=100> = [100, 100, 100]
let b: List<1..=90> = [12, 18]
print(a.fold(^), a.fold(+), b.fold(gcd))
