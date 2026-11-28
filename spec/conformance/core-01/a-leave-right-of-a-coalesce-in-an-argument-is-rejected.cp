// expect: E0410
// rule: 01.7.6
// `u ?? return 5` as an argument leaves from inside a part of a value: the call is half worked out.
fn sq(x: Int) -> Int = x * x
fn g(u: ?Int) -> Int:
    sq(u ?? return 5) + 1 // <- here
print(g(None))
