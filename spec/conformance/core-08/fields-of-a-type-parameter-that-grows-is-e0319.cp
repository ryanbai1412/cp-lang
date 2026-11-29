// expect: E0319
// rule: 08.2.13
// engines: next
// Instances that reach their own walk again at a larger type would never end.
struct Box<T>(v: T)
fn ping<T>(x: T) -> Int:
    var n = 0
    for _ in fields(x): n += 1
    pong(x)
fn pong<T>(x: T) -> Int = ping(Box(x))  // <- here
print(ping(Box(1)))
