// expect: ok, output "2"
// rule: 05.10.18
// A written local fn type that says `lends` takes a lambda returning a lend (decision 782).
let a = [[1], [2, 3]]
let g: Int -> lends List<Int> = v => a[v]
print(g(1).len)
