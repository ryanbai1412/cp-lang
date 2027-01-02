// expect: ok, output "3"
// rule: 05.10.4
fn read(mut x: Int, f: Int -> Int) -> Int = x + f(0)
fn run(test: Bool):
    var turn = [1]
    var other = [2]
    var f: Int -> Int = i => i
    if test:
        f = i => other[i]
    else:
        f = i => turn[i]
        return
    print(read(mut turn[0], f))
run(true)
