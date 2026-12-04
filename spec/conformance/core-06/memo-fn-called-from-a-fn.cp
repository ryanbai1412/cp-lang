// expect: ok, output "55 8 8"
// rule: 06.4.1
// A top-level `@memo` fn is called from other fns, as any top-level fn is, keyed by a declared
// domain or by a range over a top-level value.
let n: Int = 10
domain D = 0..=n
@memo(array)
fn fib(k: D) -> Int = if Int(k) < 2: Int(k) else: fib(D(Int(k) - 1)) + fib(D(Int(k) - 2))
@memo(map)
fn steps(k: Int) -> Int = if k <= 1: 0 else: 1 + steps(if k % 2 == 0: k / 2 else: 3 * k + 1)
fn last() -> Int = fib(D(n))
fn both(k: Int) -> (Int, Int) = (fib(D(k)), steps(k))
let (a, b) = both(6)
print(last(), a, b)
