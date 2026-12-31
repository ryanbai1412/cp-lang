// expect: E0203
// has: "has no member `max_by`"
// has: "its methods are `argmax`"
// A member a type lacks lists the type's methods that share a word with it first: `max_by`
// leads with `argmax` and `max`, not the alphabet's `add`.
let xs = [3, 1, 2]
print(xs.max_by(x => -x))  // <- here
