// expect: E0403
// rule: 05.3.3
// has: "a `mut self` method needs a place"
// A field of a call's result is no place: a `mut self` method on it would write nothing (R3).
struct N:
    var key: ?Int

fn mk() -> N = N(Some(3))

let k = mk().key.take()  // <- here
print(k!)
