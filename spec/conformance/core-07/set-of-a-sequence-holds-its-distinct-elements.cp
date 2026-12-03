// expect: ok, output "3 1 2 3 2 3"
// rule: 07.8.1
// `Set(s)` converts any sequence, as `List(s)` does: a list, a generator or a word, each element
// once in `<` order, and `Set()` is still the empty set.
let s = Set([3, 1, 3, 2])
var e: Set<Int> = Set()
e.add(4)
print(s.len, List(s), Set(x % 2 for x in 0..9).len, Set("abca").len + e.len - 1)
