// expect: R0201
// input: "9\n"
// rule: 03.4.2
var g: Int = read()
fn reset():
    g = 2
fn run():
    let prev = g
    reset()
    if g >= 0:
        if g < 7:
            let x: 0..7 = prev // <- here
            print(x)
run()
