// expect: E0606
// has: "`in` is for sets, maps and ranges, where it is fast"
// `in` is sub-linear only (R12.4.7): a list has no `Contains`, and its linear scan is spelled out.
let s = Set([1, 2])
print(yes(1 in s))
print(yes(3 in [1, 2, 3]))  // <- here
