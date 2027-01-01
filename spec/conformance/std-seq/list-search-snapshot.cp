// expect: ok, output "10 2 1"
// input: "5\n"
let n: Int = read()
var xs = [i for i in 0..n]
fn cut(p: Int) -> Int = Int(xs.bsearch(x => x >= p))
var total = 0
for i in 0..n: total += cut(i)
// Later probes still see the original list after the predicate replaces it.
fn change(x: Int) -> Bool:
    xs = [8]
    x >= 2
fn replacing() -> Int = Int(xs.bsearch(change))
print(total, replacing(), xs.len)
