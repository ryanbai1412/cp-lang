// expect: E0322
// rule: 03.2.9
// input: "3\n"
fn inc(x: Int) -> Int = x + 1
let n: Int = read()
var f: Int -> Int = inc
for i in 0..n:
    let g = f
    f = x => g(x) + i // <- here
print(f(0))
