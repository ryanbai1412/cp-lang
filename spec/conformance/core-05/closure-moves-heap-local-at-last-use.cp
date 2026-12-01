// expect: ok, output "6"
// rule: 05.10.15
// gap: move closures (decision 768) are not implemented yet
// `move` takes `base` into the lambda, which owns it and can be returned.
fn adder(xs: List<Int>) -> (Int -> Int):
    let base = xs.clone()
    move x => x + base[0]
print(adder([5])(1))
