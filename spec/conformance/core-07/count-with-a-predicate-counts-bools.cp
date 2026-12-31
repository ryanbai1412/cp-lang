// expect: ok, output "2 2 2 3 4"
// rule: 07.9.4
// A predicate and a generator of tests both count matches.
let b = [true, false, true, false]
print(b.count(x => x), count(x for x in b), b.count(x => not x), [1, 2, 3].count(), b.len)
