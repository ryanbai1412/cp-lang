// expect: E0607
// rule: 05.2.2 05.11.1
var row = [7]
fn length() -> Int = row.len
let ask = length
let saved = row  // <- here
print(ask())
print(saved)
