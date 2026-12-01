// expect: ok, output "6"
// rule: 05.10.2
// gap: last-use captures moving into closures (decision 759) are not implemented yet
// `base` is captured at its last use and only read, so it moves in; the lambda owns it and can be returned.
fn adder(xs: List<Int>) -> (Int -> Int):
    let base = xs.clone()
    x => x + base[0]
print(adder([5])(1))
