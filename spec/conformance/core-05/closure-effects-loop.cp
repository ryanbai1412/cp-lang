// expect: E0602
// rule: 05.10.4
fn read(mut x: Int, f: Int -> Int) -> Int = x + f(0)
fn run():
    var turn = [1]
    var f: Int -> Int = i => i
    for i in 0..2:
        print(read(mut turn[0], f)) // <- here
        f = k => turn[k]
run()
