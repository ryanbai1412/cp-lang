// expect: ok, output "2 YES\n0 0"
// rule: 01.8.4
// A range may end at `Int.MAX`: `..=` names its last position, so none past it is computed.
let r = Int.MAX - 1..=Int.MAX
print(r.len, yes(Int.MAX in r))
print((Int.MAX..=Int.MAX - 1).len, (5..=4).len)
