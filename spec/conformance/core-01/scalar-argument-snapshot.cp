// expect: ok, output "7 8\n8 9 10\n10 11"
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
    let triple = (x, advance(mut x), advance(mut x))
    print(triple.0, triple.1, triple.2)
    let nested = ((false, x), advance(mut x))
    print(nested.0.1, nested.1)
run()
