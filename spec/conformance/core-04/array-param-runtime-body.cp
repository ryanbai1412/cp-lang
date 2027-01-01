// expect: ok, output "4 17"
// rule: 04.2.25
// input: "3\n"
// A body captures the same immutable binding that ends the signature axis.
let n: Int = read()
fn inspect(xs: [0..=n]?Int) -> (Int, Int) = (xs.len, xs[n]!)
fn make() -> (Int, Int):
    var xs: [0..=n]?Int = None
    xs[n] = 17
    inspect(xs)
let (size, last) = make()
print(size, last)
