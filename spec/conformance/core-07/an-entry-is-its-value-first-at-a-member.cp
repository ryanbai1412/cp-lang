// expect: ok, output "6 8 1\n2 2\n3\n1 1"
// rule: R06.4.12
// An entry reads as its value first at a member (decision 808): `.val` and `.idx` of a
// `(val:, idx:)` element are the element's, `.key` (which it lacks) is the entry's. `last`
// answers an entry, and a tuple literal reads an entry part as the wanted part's type.
let s: List<(val: Int, idx: Int)> = [(val: 4, idx: 7), (val: 6, idx: 8)]
print(s.last!.val, s.last!.idx, s.last!.key)
let a = [5, 9, 2]
print(a.last!.key, a.last!.val)
let road = [[1, 2], [3, 4]]
let b = [0, 1]
print(road[b.last!][0])
let t: (Int, Int) = (1, b.last!)
print(t)
