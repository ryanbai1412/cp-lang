// expect: R0502 (checked)
// rule: 02.3.2
// input: "0120\n"
// A `Str of` read validates its characters: one outside the alphabet traps as input outside its
// contract, like a range read.
let s: Str of "01" = read() // <- here
print(s.len)
