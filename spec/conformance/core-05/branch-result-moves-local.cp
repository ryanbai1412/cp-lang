// expect: E0608
// rule: 05.2.2
fn run(flag: Bool):
    let x = [7]
    let y = if flag: x else: [1]
    print(x, y)  // <- here
run(true)
