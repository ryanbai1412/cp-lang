// expect: E0603
// rule: 05.10.18
// A written local fn type promises an owned result, as a parameter's does (decision 782).
let a = [[1], [2, 3]]
let g: Int -> List<Int> = v => a[v] // <- here
print(g(1).len)
