// expect: E0503
// rule: 05.2.3
// has: "write `mut n`: the fn gets the variable itself"
// C's `&n` given to a `mut` parameter: the mark is `mut n`.
fn bump(mut x: Int):
    x += 1
var n = 0
bump(&n) // <- here
print(n)
