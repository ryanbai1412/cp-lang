// expect: R0101
// rule: 04b.1.5
// input: "2\n"
// A cut past a run of `Int` cuts traps, as a key past a run of `Int`s does.
let a = [1, 4, 5]
let ks = a.keys
var p = [ks.start..=ks.end] _ => 0
let n: Int = read()
let b = [0 for _ in 0..n + 2]
print(p[b.keys.end]) // <- here
