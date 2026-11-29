// expect: E0328
// rule: 06.4.17
// engines: next
// has: "`@test` fn `t` takes the parameter `self`"
@test
fn t(self: Int): // <- here
    assert self == 0
print(1)
