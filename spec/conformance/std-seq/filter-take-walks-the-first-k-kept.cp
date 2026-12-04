// expect: ok, output "2 4\n6 8\n3 6 9"
// rule: 07.7.3 07.7.2
// `take`/`drop` on a walk-only `filter` are walks: `take` stops pulling after the first k kept,
// so it ends even on an endless source.
let a = [1, 2, 3, 4, 5, 6, 7, 8]
let even = a.filter(x => x % 2 == 0)
print(List(even.take(2)))
print(List(even.drop(2)))
print(List((1..).filter(x => x % 3 == 0).take(3)))
