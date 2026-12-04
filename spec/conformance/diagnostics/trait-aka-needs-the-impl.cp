// expect: E0203
// has: "`B` has no member `len`"
// lacks: "spelled"
// A trait fn's `@aka` is offered only on a type that has the fn: `B` is no `Seq` (R12.13.1).
struct B(v: Int)
let b = B(1)
print(b.len)  // <- here
