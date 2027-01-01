// expect: ok, output "true"
// rule: 02.10.1
// input: "3\n2\n4\n"
// `if`/`else` branches are siblings unified to one type, so two positions of `Pos` give a `Pos`.
let n: 1..=5 = read()
domain Pos = 1..=2 * n
let a: Pos = read()
let b: Pos = read()
var kept: [Pos]Bool = false
kept[if n > 2: a else: b] = true
print(if kept[a]: "true" else: "false")
