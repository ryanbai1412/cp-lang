// expect: ok, output "1 3 4"
// rule: 06.3.1 06.3.2
use std.seq.*
fn example() -> Gen<Int>:
    chain([1], [3, 4])
print(example())
