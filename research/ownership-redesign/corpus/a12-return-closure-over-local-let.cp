// expect: ok
// idiom: A12
fn adder(xs: List<Int>) -> (Int -> Int):
    let base = xs.clone()
    return x => x + base[0]
print(adder([3])(4))
