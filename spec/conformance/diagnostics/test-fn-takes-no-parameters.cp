// expect: E0328
// rule: 06.4.17
// engines: next
// has: "`@test` fn `t` takes the parameter `x`"
@test
fn t(x: Int): // <- here
    assert x == 0
print(1)
