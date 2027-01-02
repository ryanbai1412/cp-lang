// expect: E0608
// rule: 05.2.2 05.8.2 05.11.1
var row = [7]
var rows = [[1]]
fn key() -> Int:
    row.push(9)
    0
rows[key()] = row  // <- here
