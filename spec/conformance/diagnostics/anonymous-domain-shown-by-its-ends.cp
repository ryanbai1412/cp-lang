// expect: E0302
// rule: 04.4.30
// engines: next
// input: "3 1 2 3"
// has: "`Array<0..n, Int>`"
// An anonymous domain has no name, so a message writes its ends as the program does.
let n = read<1..=5>()
let a = read<[n]Int>()
let s: Bool = a // <- here
print(s)
