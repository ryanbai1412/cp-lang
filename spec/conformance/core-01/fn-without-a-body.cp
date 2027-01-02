// expect: E0104
// rule: 01.9.1
// Only a trait's member leaves its body out; a plain fn says what it returns.
fn t(m: Int) -> Int // <- here
print(t(1))
