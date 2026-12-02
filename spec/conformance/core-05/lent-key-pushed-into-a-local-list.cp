// expect: ok, output "2 bb"
// rule: 05.7.9
// A fn-type result lent from `by` may be pushed into a local list that dies by return.
fn keys(names: List<Str>, by: Str -> lends Str) -> Int:
    var ks: List<Str> = []
    for s in names: ks.push(by(s))
    print(ks.len, ks[1])
    ks.len
let n = keys(["a", "bb"], s => s)
