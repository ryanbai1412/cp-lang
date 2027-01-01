// expect: E0209
// rule: 01.6.1
fn read_constant() -> Int = A + 1
fn indirect() -> Int = read_constant()
const A = indirect() // <- here
print(A)
