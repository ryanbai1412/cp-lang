// expect: ok, output "1 2 3\n4 5 6\n1 2 3 4 5 6"
// rule: 10.3.6
// `[R, C]T` prints one row per line, its elements joined by `io.sep`; `sep:` joins them all.
let g = "1 2 3 4 5 6".parse<[2, 3]Int>()!
print(g)
print(g, sep: " ")
