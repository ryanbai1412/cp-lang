// expect: E0603
// rule: 05.7.5
// A closure that captures a local `var` still used after it is lent from it, so it can't outlive the fn: returning it is refused.
fn counter() -> (() -> Int):
    var c = 0
    let next = () => c + 1
    print(c)
    next // <- here
print(counter()())
