let xs = [3, 1, 2]
let ‸1m = xs.argmax()
let ‸2p = (1, 'a')
let ‸3c = Counter<Int>()
let ‸4g: [3]Int = 0
print(m!, p.0, c[1], g[0])
// A type reads as the program writes it: `?T`, `[n]T`, `(A, B)`, and a struct by its bare
// name, never its std path.
// expect 1: ?Int
// expect 2: (Int, Char)
// expect 3: Counter<Int, Int>
// expect 4: [3]Int
// expect-diags: none
