// expect: ok, output "5 1\n9 2\n9 3"
// rule: 01.7.1
var calls = 0
fn count(x: Int) -> Int:
    calls += 1
    x
fn choose(a: ?Int, b: ?Int) -> Int:
    if let x = a, let y = b: count(x + y) else: count(9)
print(choose(Some(2), Some(3)), calls)
print(choose(None, Some(3)), calls)
print(choose(Some(2), None), calls)
