// expect: ok, output "8 1 6"
// rule: 01.9.1
fn unwrap<T>(var x: T) -> T:
    struct Wrap: value: T
    let w: Wrap = Wrap(x)
    w.value
fn twice(n: Int) -> Int:
    struct Wrap: value: Int
    let w = Wrap(n)
    w.value * 2
print(unwrap(8), if unwrap(true): 1 else: 0, twice(3))
