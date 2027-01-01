// expect: E0606
// rule: 10.2.3
fn token<T: Read>() -> T = read<T>()
let b = token<Bool>() // <- here
print(yes(b))
