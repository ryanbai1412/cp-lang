// expect: ok, output "1 2\n1"
// `List(xs)` of a list already made by `List(..)` is a `List<Int>` (fuzz seed 76: link found
// no `into` for printing it, and indexing it printed nothing).
let l2 = [1, 2]
let l3 = List(l2)
let l4 = List(l3)
print(l4)
print(l4[0])
