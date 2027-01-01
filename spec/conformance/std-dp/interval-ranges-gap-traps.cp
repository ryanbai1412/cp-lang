// expect: R0001 (checked)
// The positions between the two endpoints must all belong to the interval.
domain V = 0..5
let t: [V.ranges]Int = 0
print(t[V.range.step(2).rev]) // <- here
