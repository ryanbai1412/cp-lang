// expect: ok, output "3 30 50"
// input: "5\n"
// rule: 04.2.25
let n: 3..=8 = read()
fn show(xs: [3..=n]Int):
    print(xs.len, xs[3], xs[n])
show([3..=n] i => i * 10)
