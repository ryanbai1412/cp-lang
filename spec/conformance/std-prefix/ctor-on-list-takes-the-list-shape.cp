// expect: ok, output "7"
// R02.11.4 selects the list constructor by its one type argument.
let l: List<Int> = [4, 1, 5]
let p: Prefix<Int> = Prefix<Int>(l)
let xs = [3, 1, 4]
let q: Prefix<Int> = Prefix<Int>(xs)
print(p.fold(0..1) + q.cut(1))
