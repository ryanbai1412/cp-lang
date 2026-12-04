// expect: E0203
// has: "the parts of a tuple have numbers, not names: `.0` to `.2`"
// A tuple's parts are `.0`, `.1`, ..; a name, as a struct's field would have, is no part.
let p = (3, 4, 5)
print(p.0)
print(p.y)  // <- here
