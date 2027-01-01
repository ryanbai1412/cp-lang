// expect: E0322
// rule: 03.2.9
struct Grow<T>(x: Grow<List<T>>) // <- here
fn check(x: Grow<Int>):
    let y = x
    print(1)
print(1)
