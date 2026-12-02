// expect: ok, output "3"
// rule: 05.10.15
fn adder(xs: List<Int>) -> (Int -> Int):
    let s = xs.sorted()
    move x => x + s[0]
print(adder([7, 2, 5])(1))
