// expect: ok, output "9\n3\n2"
// rule: R07.9.9
// Over `S: Seq<T>` a search's hit is `S.Hit`, bounded `ReadsAs<T>`: it reads as `T` in a `var`,
// at an operator and as a result, whether `S` answers entries or bare elements.
fn last<S: Seq<T>, T>(s: S) -> lends T:
    var y = s.first!
    for x in s: y = x
    y
fn top<S: Seq<Int>>(s: S) -> Int = s.max()! + 0
print(last([5, 9]))
print(top([1, 3, 2].rev))
print(last(0..3))
