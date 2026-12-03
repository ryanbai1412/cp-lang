// expect: ok, output "1 3 2 0\n2 1 0"
// rule: 04.4.33
// `D.sort(by: k)` orders a domain's positions into a new list, ties in walk order; a range too.
domain D = 0..4
let a: [D]Int = [5, 1, 3, 1]
print(D.sort(by: d => a[d]))
let r = 0..3
print(r.sort(by: x => -x))
