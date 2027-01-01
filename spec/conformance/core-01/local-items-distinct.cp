// expect: E0302
// rule: 01.9.1
fn test(b: Bool):
    struct Boxed: x: Int
    let outer = Boxed(3)
    if b:
        struct Boxed: x: Int
        let inner: Boxed = outer // <- here
        print(inner.x)
test(true)
