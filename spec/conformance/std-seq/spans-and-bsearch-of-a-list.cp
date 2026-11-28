// expect: ok, output "1 3 1\n1\n4 3 2 1"
// rule: std.seq.spans
// `spans` and `bsearch` take a list, whose keys are `Int`s and have no count of their own: a
// list's cuts come from its own keys, so neither needs `D: Domain` (R04.8.11).
let s = [2, 1, 1].spans()
print(s[0].len, s[1].len, s[2].len)
print(Int([1, 3, 5].bsearch(x => x >= 3)))
domain D = 0..4
let a: [D]Int = [D] d => [1, 3, 3, 5][d.ord]
let t = a.spans()
print(t[D(0)].len, t[D(1)].len, t[D(2)].len, t[D(3)].len)
