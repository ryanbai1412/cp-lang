// expect: ok, output "1 6\n2 7\n\n1 5\n2 9"
// rule: std.seq.Keyed
// a slice's `items` is its `Keyed` impl's, which holds only when the source is `Indexed`
let a = [5, 6, 7]
print([(e.key, e.val) for e in a[1..].items])
print([(e.key, e.val) for e in [1, 2][2..].items])
domain V = 0..4
let t: [V]Int = [4, 5, 9, 3]
for (v, x) in t[1..3].items: print(v.ord, x)
