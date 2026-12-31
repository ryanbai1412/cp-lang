// expect: ok, output "30 3|10 1\n2 2\nYES"
// rule: std.seq.keyed
// `keyed(by:)` is its own overload (R06.1.6): each key is `by(x)`, of the fn's result type,
// so `find` answers with that key; `keys:` and `by:` together fit neither overload.
print("|".join(["{k} {x}" for (k, x) in [3, 1].keyed(by: x => x * 10).items]))
let (k, x) = ["a", "bb"].keyed(by: s => s.len).items.find(p => p.val.len == 2)!
print(k, x.len)
print(yes([1, 2].keyed(by: x => x).items.all(p => p.key == p.val)))
