// expect: E0303
// has: "a slice indexes a range of positions: `xs.slice(0..2)`"
// JavaScript's `xs.slice(a, b)`: two bounds where a fn takes one range are the range `a..b` (R06.1.5).
let xs = [1, 2, 3]
print(xs.slice(0, 2))  // <- here
