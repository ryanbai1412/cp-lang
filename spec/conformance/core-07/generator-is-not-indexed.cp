// expect: E0305
// rule: 07.2.10
// has: "no `Indexed` impl"
fn g() -> yields Int:
    yield 1
print(g()[0]) // <- here
