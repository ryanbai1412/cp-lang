// expect: ok, output "7 8"
// rule: 01.5.4
fn advance(mut x: Int) -> Int:
    x += 1
    x
fn show(before: Int, after: Int):
    print(before, after)
fn run():
    var x = 7
    let before = x
    show(before, advance(mut x))
run()
