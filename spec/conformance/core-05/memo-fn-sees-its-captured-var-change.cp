// expect: E0311
// rule: 05.10.8
// A `@memo` fn may not capture a `var` it could see change: `k = 2` would stale `g`'s table.
fn f(n: Int) -> Int:
    var k = 1
    @memo(map)
    fn g(i: Int) -> Int = i * k
    k = 2 // <- here
    g(n)
print(f(3))
