// expect: ok, output "0 1\n1 1"
// rule: 07.7.4
// `chain`'s item is its sequences' item, so a `by:` key reads its fields with nothing else
// saying what the item is.
let xs = [(a: 1, b: 2), (a: 0, b: 5)]
let ends = chain(xs.map(x => (at: x.a, open: true)), xs.map(x => (at: x.b, open: false)))
for e in List(ends).sorted(by: e => e.at).take(2): print(e.at, if e.open: 1 else: 0)
