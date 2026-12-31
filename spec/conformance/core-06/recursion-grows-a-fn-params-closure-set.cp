// expect: ok, output "14 8"
// rule: 06.1.7
// A fn's own recursive call can add a closure to its fn parameter; both callers pass the same closure, so one instance serves both.
fn pick(n: Int, f: (Int) -> Int) -> Int:
    if n == 0: return f(7)
    if n % 2 == 0: return pick(n - 1, x => x * 2)
    pick(n - 1, f)
let inc = (x: Int) => x + 1
print(pick(4, inc), pick(1, inc))
