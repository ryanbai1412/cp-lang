// expect: E0608
// rule: 05.2.2 05.11.1
var row = [7]
fn length() -> Int = row.len
fn indirect() -> Int = length()
let taken = row
print(indirect())  // <- here
print(taken)
