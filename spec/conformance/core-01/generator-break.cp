// expect: ok, output "7"
// rule: 01.7.2
// A break in the consumer stops just the generator. The surrounding
// loop still leaves only through its return.
fn values() -> yields Int:
    yield 2
    yield 9
fn sum() -> Int:
    var x = 3
    while true:
        for v in values():
            x += v
            break
        if x > 5: return x
print(sum())
