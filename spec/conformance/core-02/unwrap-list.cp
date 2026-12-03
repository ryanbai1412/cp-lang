// expect: ok, output "3\n1 2 3"
// rule: 02.4.8
// `x!` on a `List<?T>` is every element present, as a `List<T>`.
var xs: List<?Int> = []
for i in 1..=3: xs.push(Some(i))
let ys = xs!
print(ys.len)
print(ys)
