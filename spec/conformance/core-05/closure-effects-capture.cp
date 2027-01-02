// expect: E0607
// rule: 05.10.4
fn run(test: Bool):
    let xs = [1]
    var f: Int -> Int = i => i
    if test:
        f = i => xs[i]
    else:
        f = i => i
    let ys = xs // <- here
    print(f(0), ys)
run(true)
