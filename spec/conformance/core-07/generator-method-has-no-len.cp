// expect: E0203
// rule: 07.2.13 12.13.1
// has: "a.merge_sorted([2, 4]).count()"
// `merge_sorted` is a generator called as a method: its `Gen<T>` is walk-only, so `.len` suggests `.count()`.
let a = [1, 3, 5]
print(a.merge_sorted([2, 4]).len) // <- here
