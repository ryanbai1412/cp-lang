// expect: E0603
// rule: 06.3.2 05.7.3
// has: "borrows `xs`"
use std.seq.*
fn example() -> Gen<Int>:
    let xs = [3, 4]
    chain([1], xs) // <- here
print(example())
