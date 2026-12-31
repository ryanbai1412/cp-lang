// expect: ok, output "5"
// input: "abc\nde\n"
// rule: 04.3.4
// A getter of a `let` is a fixed end too: both spellings of `[0..=s.len, 0..=t.len]` are one type.
let s: Str = read()
let t: Str = read()
var d: [0..=s.len, 0..=t.len]Int = [0..=s.len, 0..=t.len] (i, j) => i + j
print(d[s.len, t.len])
