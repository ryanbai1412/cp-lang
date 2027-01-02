// expect: E0607
// rule: 05.2.2 05.8.2
fn run():
    var b = [7]
    var xs = [[1]]
    fn key() -> Int:
        b.push(9)
        0
    xs[key()] = b  // <- here
    print(xs[0])
run()
