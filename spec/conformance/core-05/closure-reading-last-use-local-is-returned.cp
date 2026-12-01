// expect: E0603
// rule: 05.10.2
// Without `move` the lambda uses `c` in place, so it can't leave `c`'s scope, even at `c`'s last use (decision 768).
fn counter() -> (() -> Int):
    var c = 0
    () => c // <- here
print(counter()())
