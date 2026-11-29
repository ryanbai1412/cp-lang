// expect: ok, output "5\n1\n15"
// rule: 01.7.1
// input: "5\n"
// The names an `is` binds reach the rest of its `and` chain and what the test guards, in an
// `if` and a `while` alike; `not (e is p)` is a value.
let a: ?Int = read<Int>()
if a is Some(v) and v > 3:
    print(v)
else:
    print(0)
print(if not (a is None): 1 else: 0)
fn total(o: ?Int) -> Int:
    var n = 0
    var p = o
    while p is Some(x) and x > 0:
        n += x
        p = if x > 1: Some(x - 1) else: None
    n
print(total(a))
