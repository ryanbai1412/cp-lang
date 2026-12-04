// expect: ok, output "6"
// rule: 06.4.1
// A top-level `@memo(array)` fn calls itself from a lambda in its own body.
@memo(array)
fn f(i: 0..=5) -> Int = if i == 0: 0 else: [1, 2].map(x => f(i - 1) + x).max()!
print(f(3))
