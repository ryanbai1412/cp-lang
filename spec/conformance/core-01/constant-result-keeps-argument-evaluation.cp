// expect: ok, output "1 2"
// rule: 01.7.1
// The selector always returns the same tag. Its argument still runs once
// and mutates a value that was known before the call.
enum Path = First | Second
fn choose(x: Int) -> Path = Path.Second
fn advance(mut x: Int) -> Int:
    x += 1
    x
fn run():
    var x = 0
    let path = choose(advance(mut x))
    if path == Path.First:
        assert x == 0
    if x == 0: print(0)
    else: print(x, 2)
run()
